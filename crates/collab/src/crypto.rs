//! Invite codes, authenticated encryption and the framed transport codec.
//!
//! An invite carries the host, its port, a 32-byte secret and a display name.
//! The secret never travels as raw bytes: the code embeds it behind base64url,
//! and every frame is sealed with ChaCha20-Poly1305 under a key derived with
//! SHA-256. Each frame gets its own random nonce, and the protocol tag is
//! authenticated as associated data.

use std::fmt;
use std::io::{Read, Write};

use base64::Engine;
use base64::engine::general_purpose::URL_SAFE_NO_PAD;
use chacha20poly1305::aead::{Aead, KeyInit, Payload};
use chacha20poly1305::{ChaCha20Poly1305, Key, Nonce};
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};

use crate::error::{CollabError, Result};
use crate::proto::Msg;

/// Length of a session secret in bytes.
pub const SECRET_LEN: usize = 32;
/// Length of a ChaCha20-Poly1305 nonce in bytes.
pub const NONCE_LEN: usize = 12;
/// Length of the authentication tag appended by ChaCha20-Poly1305.
pub const TAG_LEN: usize = 16;
/// Largest plaintext accepted in one framed message (8 MiB).
pub const MAX_FRAME: usize = 8 << 20;
/// Prefix of a shareable invite code.
pub const INVITE_PREFIX: &str = "tavryne://share/";
/// Associated data authenticated with every transport frame.
pub const FRAME_AAD: &[u8] = b"tavryne-collab/frame/v1";

/// A 32-byte session secret.
pub type Secret = [u8; SECRET_LEN];

/// Fill `N` bytes from the operating system's random source.
pub fn random<const N: usize>() -> Result<[u8; N]> {
    let mut bytes = [0u8; N];
    getrandom::getrandom(&mut bytes).map_err(|error| {
        CollabError::crypto(format!("the system random source failed: {error}"))
    })?;
    Ok(bytes)
}

/// Generate a fresh session secret.
pub fn new_secret() -> Result<Secret> {
    random::<SECRET_LEN>()
}

/// Derive the AEAD key for a session secret.
pub fn derive_key(secret: &Secret) -> [u8; 32] {
    Sha256::digest(secret).into()
}

fn cipher(secret: &Secret) -> ChaCha20Poly1305 {
    let key = derive_key(secret);
    ChaCha20Poly1305::new(Key::from_slice(&key))
}

/// Encrypt `plain` with a fresh random nonce.
///
/// The returned buffer is `nonce || ciphertext || tag`. `aad` is authenticated
/// but not stored, so both sides must supply the same value.
pub fn seal(secret: &Secret, aad: &[u8], plain: &[u8]) -> Result<Vec<u8>> {
    let nonce_bytes = random::<NONCE_LEN>()?;
    let nonce = Nonce::from_slice(&nonce_bytes);
    let sealed = cipher(secret)
        .encrypt(nonce, Payload { msg: plain, aad })
        .map_err(|_| CollabError::crypto("the message could not be encrypted"))?;
    let mut out = Vec::with_capacity(NONCE_LEN.saturating_add(sealed.len()));
    out.extend_from_slice(&nonce_bytes);
    out.extend_from_slice(&sealed);
    Ok(out)
}

/// Decrypt and authenticate a buffer produced by [`seal`].
pub fn open(secret: &Secret, aad: &[u8], sealed: &[u8]) -> Result<Vec<u8>> {
    if sealed.len() < NONCE_LEN + TAG_LEN {
        return Err(CollabError::crypto("the sealed frame is too short"));
    }
    let (nonce_bytes, ciphertext) = sealed.split_at(NONCE_LEN);
    let nonce = Nonce::from_slice(nonce_bytes);
    cipher(secret)
        .decrypt(
            nonce,
            Payload {
                msg: ciphertext,
                aad,
            },
        )
        .map_err(|_| CollabError::crypto("the frame could not be authenticated"))
}

/// A length-prefixed, encrypted frame codec over any `Read`/`Write` pair.
///
/// Every frame is a big-endian `u32` byte count followed by a sealed message.
/// The plaintext limit is [`MAX_FRAME`]; a frame that lies about its length is
/// rejected before any large allocation. Instances are cheap to clone and safe
/// to use from a reader and a writer thread at the same time, because every
/// frame carries its own nonce.
#[derive(Clone)]
pub struct FrameCodec {
    secret: Secret,
    aad: Vec<u8>,
}

impl fmt::Debug for FrameCodec {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("FrameCodec")
            .field("secret", &"<redacted>")
            .field("aad_len", &self.aad.len())
            .finish()
    }
}

impl FrameCodec {
    /// Codec for the standard transport protocol tag.
    pub fn new(secret: Secret) -> Self {
        Self {
            secret,
            aad: FRAME_AAD.to_vec(),
        }
    }

    /// Codec with a caller-supplied associated-data tag.
    pub fn with_aad(secret: Secret, aad: impl Into<Vec<u8>>) -> Self {
        Self {
            secret,
            aad: aad.into(),
        }
    }

    pub fn secret(&self) -> &Secret {
        &self.secret
    }

    /// Largest accepted plaintext.
    pub fn max_frame(&self) -> usize {
        MAX_FRAME
    }

    fn seal(&self, plain: &[u8]) -> Result<Vec<u8>> {
        seal(&self.secret, &self.aad, plain)
    }

    fn open(&self, sealed: &[u8]) -> Result<Vec<u8>> {
        open(&self.secret, &self.aad, sealed)
    }

    /// Write one encrypted frame and flush it.
    pub fn write<W: Write>(&self, writer: &mut W, plain: &[u8]) -> Result<()> {
        if plain.len() > MAX_FRAME {
            return Err(CollabError::FrameTooLarge {
                size: plain.len(),
                limit: MAX_FRAME,
            });
        }
        let sealed = self.seal(plain)?;
        let length = u32::try_from(sealed.len()).map_err(|_| CollabError::FrameTooLarge {
            size: sealed.len(),
            limit: MAX_FRAME,
        })?;
        writer.write_all(&length.to_be_bytes())?;
        writer.write_all(&sealed)?;
        writer.flush()?;
        Ok(())
    }

    /// Read one encrypted frame.
    ///
    /// I/O errors (including a clean EOF) are returned as [`CollabError::Io`].
    /// A length outside the protocol limits is rejected before the body is
    /// read.
    pub fn read<R: Read>(&self, reader: &mut R) -> Result<Vec<u8>> {
        let mut length = [0u8; 4];
        reader.read_exact(&mut length)?;
        let size = u32::from_be_bytes(length) as usize;
        let maximum = MAX_FRAME.saturating_add(NONCE_LEN + TAG_LEN);
        if size < NONCE_LEN + TAG_LEN {
            return Err(CollabError::crypto("the sealed frame is too short"));
        }
        if size > maximum {
            return Err(CollabError::FrameTooLarge {
                size,
                limit: maximum,
            });
        }
        let mut buffer = vec![0u8; size];
        reader.read_exact(&mut buffer)?;
        let plain = self.open(&buffer)?;
        if plain.len() > MAX_FRAME {
            return Err(CollabError::FrameTooLarge {
                size: plain.len(),
                limit: MAX_FRAME,
            });
        }
        Ok(plain)
    }

    /// Write one protocol message as a framed JSON document.
    pub fn write_msg<W: Write>(&self, writer: &mut W, msg: &Msg) -> Result<()> {
        let plain = serde_json::to_vec(msg)?;
        self.write(writer, &plain)
    }

    /// Read one protocol message from a frame.
    pub fn read_msg<R: Read>(&self, reader: &mut R) -> Result<Msg> {
        let plain = self.read(reader)?;
        Ok(serde_json::from_slice(&plain)?)
    }
}

#[derive(Serialize, Deserialize)]
struct InviteWire {
    h: String,
    p: u16,
    s: String,
    n: String,
}

/// Everything a guest needs to reach and authenticate with a host.
#[derive(Clone, PartialEq, Eq)]
pub struct Invite {
    pub host: String,
    pub port: u16,
    pub secret: Secret,
    pub name: String,
}

impl fmt::Debug for Invite {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("Invite")
            .field("host", &self.host)
            .field("port", &self.port)
            .field("secret", &"<redacted>")
            .field("name", &self.name)
            .finish()
    }
}

impl Invite {
    pub fn new(
        host: impl Into<String>,
        port: u16,
        secret: Secret,
        name: impl Into<String>,
    ) -> Self {
        Self {
            host: host.into(),
            port,
            secret,
            name: name.into(),
        }
    }

    /// `host:port`, with brackets around an IPv6 host.
    pub fn address(&self) -> String {
        if self.host.contains(':') && !self.host.starts_with('[') {
            format!("[{}]:{}", self.host, self.port)
        } else {
            format!("{}:{}", self.host, self.port)
        }
    }

    /// `tavryne://share/<base64url>`.
    ///
    /// Serializing these plain fields cannot fail; the fallback keeps the
    /// function panic-free even if the impossible happens.
    pub fn code(&self) -> String {
        self.try_code().unwrap_or_default()
    }

    /// Fallible form of [`Invite::code`].
    pub fn try_code(&self) -> Result<String> {
        let wire = InviteWire {
            h: self.host.clone(),
            p: self.port,
            s: URL_SAFE_NO_PAD.encode(self.secret),
            n: self.name.clone(),
        };
        let json = serde_json::to_vec(&wire)?;
        Ok(format!("{INVITE_PREFIX}{}", URL_SAFE_NO_PAD.encode(json)))
    }

    /// Parse and validate an invite code.
    ///
    /// Leading and trailing whitespace is ignored, so a code copied from a
    /// chat window with a trailing newline still works. Everything else is
    /// validated strictly: prefix, base64url body, JSON shape, secret length,
    /// host, port and name size.
    pub fn parse(code: &str) -> Result<Invite> {
        let trimmed = code.trim();
        let body = trimmed.strip_prefix(INVITE_PREFIX).ok_or_else(|| {
            CollabError::invite("not a Tavryne share code (they start with tavryne://share/)")
        })?;
        if body.is_empty() {
            return Err(CollabError::invite("the invite code is empty"));
        }
        if body.chars().any(char::is_whitespace) {
            return Err(CollabError::invite("the invite code contains whitespace"));
        }
        if body.len() > 4096 {
            return Err(CollabError::invite("the invite code is too long"));
        }
        let bytes = URL_SAFE_NO_PAD
            .decode(body)
            .map_err(|_| CollabError::invite("the invite code is incomplete or damaged"))?;
        let wire: InviteWire = serde_json::from_slice(&bytes)
            .map_err(|_| CollabError::invite("the invite code is damaged"))?;
        let secret_bytes = URL_SAFE_NO_PAD
            .decode(&wire.s)
            .map_err(|_| CollabError::invite("the invite secret is damaged"))?;
        let secret: Secret = secret_bytes
            .try_into()
            .map_err(|_| CollabError::invite("the invite secret has the wrong length"))?;
        validate_host(&wire.h)?;
        if wire.p == 0 {
            return Err(CollabError::invite("the invite has no port"));
        }
        if wire.n.chars().count() > 128 {
            return Err(CollabError::invite("the invite name is too long"));
        }
        Ok(Invite {
            host: wire.h,
            port: wire.p,
            secret,
            name: wire.n,
        })
    }
}

fn validate_host(host: &str) -> Result<()> {
    if host.is_empty() {
        return Err(CollabError::invite("the invite has no host"));
    }
    if host.chars().count() > 253 {
        return Err(CollabError::invite("the invite host is too long"));
    }
    if host
        .chars()
        .any(|c| c.is_whitespace() || c == '/' || c == '\\' || c == '\0')
    {
        return Err(CollabError::invite("the invite host is invalid"));
    }
    if host.contains(':') && !host.starts_with('[') && host.parse::<std::net::Ipv6Addr>().is_err() {
        // A bare IPv6 literal is allowed; a host:port leftover is not.
        return Err(CollabError::invite("the invite host is invalid"));
    }
    Ok(())
}

impl std::str::FromStr for Invite {
    type Err = CollabError;

    fn from_str(s: &str) -> Result<Self> {
        Self::parse(s)
    }
}

impl fmt::Display for Invite {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "{}", self.code())
    }
}

#[cfg(test)]
mod tests {
    use std::io::Cursor;

    use super::{
        FrameCodec, INVITE_PREFIX, Invite, MAX_FRAME, NONCE_LEN, TAG_LEN, new_secret, open, random,
        seal,
    };

    #[test]
    fn sealed_messages_round_trip() {
        let secret = new_secret().unwrap();
        let plain = b"the quick brown fox";
        let sealed = seal(&secret, b"tag", plain).unwrap();
        assert_eq!(sealed.len(), NONCE_LEN + TAG_LEN + plain.len());
        assert_eq!(open(&secret, b"tag", &sealed).unwrap(), plain);
    }

    #[test]
    fn nonces_are_random_so_equal_messages_differ() {
        let secret = new_secret().unwrap();
        let a = seal(&secret, b"tag", b"same").unwrap();
        let b = seal(&secret, b"tag", b"same").unwrap();
        assert_ne!(a, b, "a repeated nonce would leak equality");
        assert_eq!(open(&secret, b"tag", &a).unwrap(), b"same");
        assert_eq!(open(&secret, b"tag", &b).unwrap(), b"same");
    }

    #[test]
    fn a_wrong_key_is_rejected() {
        let secret = new_secret().unwrap();
        let other = new_secret().unwrap();
        let sealed = seal(&secret, b"tag", b"secret text").unwrap();
        assert!(open(&other, b"tag", &sealed).is_err());
    }

    #[test]
    fn a_wrong_associated_data_is_rejected() {
        let secret = new_secret().unwrap();
        let sealed = seal(&secret, b"one", b"text").unwrap();
        assert!(open(&secret, b"two", &sealed).is_err());
    }

    #[test]
    fn a_tampered_ciphertext_is_rejected() {
        let secret = new_secret().unwrap();
        let mut sealed = seal(&secret, b"tag", b"secret text").unwrap();
        let last = sealed.len() - 1;
        sealed[last] ^= 0x01;
        assert!(open(&secret, b"tag", &sealed).is_err());
    }

    #[test]
    fn truncated_and_empty_sealed_buffers_error() {
        let secret = new_secret().unwrap();
        let sealed = seal(&secret, b"tag", b"text").unwrap();
        for cut in [0, 1, NONCE_LEN, NONCE_LEN + TAG_LEN - 1, sealed.len() - 1] {
            assert!(open(&secret, b"tag", &sealed[..cut]).is_err(), "cut {cut}");
        }
    }

    #[test]
    fn frames_round_trip_in_order() {
        let secret = new_secret().unwrap();
        let codec = FrameCodec::new(secret);
        let mut wire = Vec::new();
        codec.write(&mut wire, b"one").unwrap();
        codec.write(&mut wire, b"two").unwrap();
        let mut cursor = Cursor::new(wire);
        assert_eq!(codec.read(&mut cursor).unwrap(), b"one");
        assert_eq!(codec.read(&mut cursor).unwrap(), b"two");
        assert!(codec.read(&mut cursor).is_err(), "clean EOF is reported");
    }

    #[test]
    fn frames_reject_a_wrong_key_and_tampering() {
        let secret = new_secret().unwrap();
        let codec = FrameCodec::new(secret);
        let other = FrameCodec::new(new_secret().unwrap());
        let mut wire = Vec::new();
        codec.write(&mut wire, b"hello").unwrap();
        assert!(other.read(&mut Cursor::new(wire.clone())).is_err());

        let last = wire.len() - 1;
        wire[last] ^= 0x80;
        assert!(codec.read(&mut Cursor::new(wire)).is_err());
    }

    #[test]
    fn frames_reject_oversized_messages_before_allocating() {
        let codec = FrameCodec::new(new_secret().unwrap());
        let mut wire = Vec::new();
        assert!(codec.write(&mut wire, &vec![0u8; MAX_FRAME + 1]).is_err());

        let mut header = Vec::from((u32::MAX).to_be_bytes());
        header.extend_from_slice(&[0u8; TAG_LEN]);
        assert!(codec.read(&mut Cursor::new(header)).is_err());
    }

    #[test]
    fn message_frames_carry_json() {
        let codec = FrameCodec::new(new_secret().unwrap());
        let msg = crate::proto::Msg::Refused { why: "no".into() };
        let mut wire = Vec::new();
        codec.write_msg(&mut wire, &msg).unwrap();
        assert_eq!(codec.read_msg(&mut Cursor::new(wire)).unwrap(), msg);
    }

    #[test]
    fn invite_codes_round_trip() {
        let invite = Invite::new("127.0.0.1", 47615, random::<32>().unwrap(), "Ada");
        let code = invite.code();
        assert!(code.starts_with(INVITE_PREFIX));
        assert!(code.starts_with("tavryne://share/"));
        assert_eq!(Invite::parse(&code).unwrap(), invite);
        assert_eq!(Invite::parse(&format!(" \n{code}\n")).unwrap(), invite);
        assert_eq!(
            Invite::parse(&format!("  {code}\n")).unwrap(),
            invite,
            "copying from chat keeps the trailing newline"
        );
    }

    #[test]
    fn invite_codes_reject_damage() {
        for bad in [
            "",
            "hello",
            "tavryne://share/",
            "tavryne://share/%%%",
            "tavryne://share/abc def",
            "FLUX1-abc",
        ] {
            assert!(Invite::parse(bad).is_err(), "{bad:?}");
        }
        let code = Invite::new("host", 1, random::<32>().unwrap(), "n").code();
        let cut = &code[..code.len() - 4];
        assert!(Invite::parse(cut).is_err());
    }

    #[test]
    fn invites_validate_host_port_secret_and_name() {
        let secret = random::<32>().unwrap();
        assert!(Invite::parse("tavryne://share/e30").is_err());
        assert!(Invite::new("", 1, secret, "n").try_code().is_ok());
        let empty_host = Invite::new("", 1, secret, "n").code();
        assert!(Invite::parse(&empty_host).is_err());
        let zero_port = Invite::new("h", 0, secret, "n").code();
        assert!(Invite::parse(&zero_port).is_err());
        let long_name = Invite::new("h", 1, secret, "x".repeat(200)).code();
        assert!(Invite::parse(&long_name).is_err());
    }

    #[test]
    fn invite_address_brackets_ipv6() {
        let secret = random::<32>().unwrap();
        let invite = Invite::new("2001:db8::1", 7000, secret, "n");
        assert_eq!(invite.address(), "[2001:db8::1]:7000");
        assert_eq!(
            Invite::new("host.example", 7000, secret, "n").address(),
            "host.example:7000"
        );
    }
}
