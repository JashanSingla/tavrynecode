//! Relay tunnelling for hosts that cannot accept a connection directly.
//!
//! The control protocol is the one implemented by `bore`: the relay greets the
//! host with a UUID challenge, the host answers with an HMAC of that UUID under
//! `SHA256(secret)`, asks for a public port with `Hello`, and receives
//! `Connection` identifiers. Each identifier is accepted on a second connection
//! and piped to the local share listener.

use std::fmt;
use std::io::{BufRead, BufReader, Read, Write};
use std::net::{IpAddr, Shutdown, SocketAddr, TcpStream, ToSocketAddrs};
use std::str::FromStr;
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::Duration;

use hmac::{Hmac, Mac};
use serde_json::{Value, json};
use sha2::{Digest, Sha256};

use crate::error::{CollabError, Result};
use crate::reach;

/// Default control port used by the relay.
pub const RELAY_CONTROL_PORT: u16 = 7835;
const MAX_CONTROL_FRAME: usize = 64 << 10;
const CONNECT_TIMEOUT: Duration = Duration::from_secs(6);
const HANDSHAKE_TIMEOUT: Duration = Duration::from_secs(10);

/// Answer a relay challenge.
///
/// The challenge is a UUID. Its 16 raw bytes are the HMAC input, matching the
/// `bore` server scheme. The key is `SHA256(secret)` and the result is
/// lowercase hex.
pub fn relay_answer(secret: &str, challenge: &str) -> Result<String> {
    let id = uuid::Uuid::parse_str(challenge.trim())
        .map_err(|error| CollabError::relay(format!("invalid relay challenge: {error}")))?;
    relay_answer_bytes(secret, id.as_bytes())
}

/// Answer a relay challenge whose raw authenticated bytes are already known.
pub fn relay_answer_bytes(secret: &str, challenge: &[u8]) -> Result<String> {
    let key = Sha256::digest(secret.as_bytes());
    let mut mac = <Hmac<Sha256> as Mac>::new_from_slice(&key)
        .map_err(|error| CollabError::relay(format!("could not set up the relay MAC: {error}")))?;
    mac.update(challenge);
    Ok(hex::encode(mac.finalize().into_bytes()))
}

/// Where to reach a relay and which secret to answer with.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct RelayConfig {
    pub host: String,
    pub port: u16,
    pub secret: Option<String>,
}

impl RelayConfig {
    pub fn new(host: impl Into<String>, port: u16) -> Self {
        Self {
            host: host.into(),
            port,
            secret: None,
        }
    }

    /// Attach the shared secret used to authenticate the control connection.
    pub fn with_secret(mut self, secret: impl Into<String>) -> Self {
        let secret = secret.into();
        self.secret = (!secret.is_empty()).then_some(secret);
        self
    }

    /// Parse `host:port` or `[ipv6]:port`.
    ///
    /// A missing port means [`RELAY_CONTROL_PORT`]. An empty host, a zero port
    /// and a host still containing a port separator are refused.
    pub fn parse(input: &str) -> Result<Self> {
        let text = input.trim();
        if text.is_empty() {
            return Err(CollabError::relay("the relay address is empty"));
        }
        let (host, port) = if let Some(rest) = text.strip_prefix('[') {
            let (host, tail) = rest
                .split_once(']')
                .ok_or_else(|| CollabError::relay("the relay IPv6 address is not closed"))?;
            let port = match tail {
                "" => RELAY_CONTROL_PORT,
                _ => {
                    let digits = tail.strip_prefix(':').ok_or_else(|| {
                        CollabError::relay("the relay address has trailing characters")
                    })?;
                    parse_port(digits)?
                }
            };
            (host.to_string(), port)
        } else {
            match text.rsplit_once(':') {
                Some((host, digits)) => {
                    if host.is_empty() {
                        return Err(CollabError::relay("the relay host is empty"));
                    }
                    if host.contains(':') && host.parse::<std::net::Ipv6Addr>().is_err() {
                        return Err(CollabError::relay(
                            "an IPv6 relay host must be written as [address]:port",
                        ));
                    }
                    (host.to_string(), parse_port(digits)?)
                }
                None => (text.to_string(), RELAY_CONTROL_PORT),
            }
        };
        validate_relay_host(&host)?;
        Ok(Self {
            host,
            port,
            secret: None,
        })
    }

    /// `host:port`, bracketing IPv6 literals.
    pub fn address(&self) -> String {
        match self.host.parse::<IpAddr>() {
            Ok(IpAddr::V6(_)) => format!("[{}]:{}", self.host, self.port),
            _ => format!("{}:{}", self.host, self.port),
        }
    }

    fn socket_addresses(&self) -> Result<Vec<SocketAddr>> {
        let addresses = (self.host.as_str(), self.port)
            .to_socket_addrs()
            .map_err(|error| CollabError::relay(format!("{}: {error}", self.address())))?
            .collect::<Vec<_>>();
        if addresses.is_empty() {
            return Err(CollabError::relay(format!(
                "{} has no address",
                self.address()
            )));
        }
        Ok(addresses)
    }
}

fn parse_port(text: &str) -> Result<u16> {
    let port: u16 = text
        .parse()
        .map_err(|_| CollabError::relay("the relay port is not a number"))?;
    if port == 0 {
        return Err(CollabError::relay("the relay port must not be zero"));
    }
    Ok(port)
}

fn validate_relay_host(host: &str) -> Result<()> {
    if host.is_empty() {
        return Err(CollabError::relay("the relay host is empty"));
    }
    if host.parse::<std::net::Ipv6Addr>().is_ok() {
        return Ok(());
    }
    if host
        .chars()
        .any(|c| c.is_whitespace() || c == '/' || c == '\\' || c == ':' || c == '[' || c == ']')
    {
        return Err(CollabError::relay("the relay host is invalid"));
    }
    Ok(())
}

impl fmt::Display for RelayConfig {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(&self.address())
    }
}

impl FromStr for RelayConfig {
    type Err = CollabError;

    fn from_str(s: &str) -> Result<Self> {
        Self::parse(s)
    }
}

impl From<&RelayConfig> for RelayConfig {
    fn from(config: &RelayConfig) -> Self {
        config.clone()
    }
}

fn read_control_frame(reader: &mut BufReader<TcpStream>) -> std::io::Result<Value> {
    let mut buffer = Vec::new();
    let read = reader
        .by_ref()
        .take(MAX_CONTROL_FRAME as u64 + 1)
        .read_until(0, &mut buffer)?;
    if buffer.last() == Some(&0) {
        buffer.pop();
    } else if read > MAX_CONTROL_FRAME {
        return Err(std::io::Error::new(
            std::io::ErrorKind::InvalidData,
            "the relay sent an oversized control frame",
        ));
    }
    if buffer.is_empty() {
        return Err(std::io::Error::new(
            std::io::ErrorKind::UnexpectedEof,
            "the relay closed the connection",
        ));
    }
    serde_json::from_slice(&buffer)
        .map_err(|error| std::io::Error::new(std::io::ErrorKind::InvalidData, error))
}

fn write_control_frame(writer: &mut TcpStream, value: &Value) -> std::io::Result<()> {
    let mut bytes = serde_json::to_vec(value)?;
    bytes.push(0);
    writer.write_all(&bytes)?;
    writer.flush()
}

fn relay_connect(config: &RelayConfig) -> Result<TcpStream> {
    let mut last: Option<CollabError> = None;
    for address in config.socket_addresses()? {
        match TcpStream::connect_timeout(&address, CONNECT_TIMEOUT) {
            Ok(stream) => {
                let _ = stream.set_nodelay(true);
                return Ok(stream);
            }
            Err(error) => {
                last = Some(CollabError::relay(format!(
                    "{} could not be reached: {error}",
                    config.address()
                )));
            }
        }
    }
    Err(last.unwrap_or_else(|| CollabError::relay("the relay could not be reached")))
}

/// A control connection to a relay.
///
/// [`RelayClient::connect`] performs the TCP connection and, when the config
/// has a secret, the challenge/answer exchange. [`RelayClient::request_tunnel`]
/// then asks for a public port.
pub struct RelayClient {
    config: RelayConfig,
    control: TcpStream,
    reader: BufReader<TcpStream>,
    public_port: Option<u16>,
}

impl RelayClient {
    /// Connect and answer the relay's UUID challenge.
    pub fn connect<C: Into<RelayConfig>>(config: C) -> Result<Self> {
        let config = config.into();
        let mut control = relay_connect(&config)?;
        let mut reader = BufReader::new(control.try_clone().map_err(|error| {
            CollabError::relay(format!("could not split the relay socket: {error}"))
        })?);
        let _ = reader.get_ref().set_read_timeout(Some(HANDSHAKE_TIMEOUT));
        if let Some(secret) = config.secret.as_deref() {
            let frame = read_control_frame(&mut reader).map_err(|error| {
                CollabError::relay(format!("{} did not answer: {error}", config.address()))
            })?;
            let challenge = frame
                .get("Challenge")
                .and_then(Value::as_str)
                .ok_or_else(|| {
                    CollabError::relay(format!(
                        "{} did not ask for a secret; check the relay configuration",
                        config.address()
                    ))
                })?;
            let answer = relay_answer(secret, challenge)?;
            write_control_frame(&mut control, &json!({ "Authenticate": answer })).map_err(
                |error| {
                    CollabError::relay(format!("could not answer the relay challenge: {error}"))
                },
            )?;
        }
        let _ = control.set_read_timeout(None);
        Ok(Self {
            config,
            control,
            reader,
            public_port: None,
        })
    }

    /// Connect, authenticate and ask the relay for a public port.
    pub fn start<C: Into<RelayConfig>>(config: C) -> Result<Self> {
        let mut client = Self::connect(config)?;
        client.request_tunnel()?;
        Ok(client)
    }

    /// Send `Hello` and return the public port the relay allocated.
    pub fn request_tunnel(&mut self) -> Result<u16> {
        write_control_frame(&mut self.control, &json!({ "Hello": 0 })).map_err(|error| {
            CollabError::relay(format!("the relay did not take a tunnel: {error}"))
        })?;
        let reply = read_control_frame(&mut self.reader)
            .map_err(|error| CollabError::relay(format!("the relay did not answer: {error}")))?;
        let port = reply
            .get("Hello")
            .and_then(Value::as_u64)
            .and_then(|port| u16::try_from(port).ok())
            .ok_or_else(|| {
                let why = reply
                    .get("Error")
                    .and_then(Value::as_str)
                    .unwrap_or("unexpected reply");
                CollabError::relay(format!(
                    "{} refused the tunnel: {why}",
                    self.config.address()
                ))
            })?;
        self.public_port = Some(port);
        let _ = self.control.set_read_timeout(Some(HANDSHAKE_TIMEOUT));
        Ok(port)
    }

    pub fn config(&self) -> &RelayConfig {
        &self.config
    }

    pub fn public_port(&self) -> Option<u16> {
        self.public_port
    }

    /// Public `host:port` as advertised by the relay.
    pub fn public_address(&self) -> Option<String> {
        self.public_port
            .map(|port| format!("{}:{port}", self.config.host))
    }

    /// Read the next `Connection` request from the relay.
    ///
    /// `Ok(None)` means the control frame was a heartbeat or an unrelated
    /// message. An I/O error means the control connection ended.
    pub fn next_connection(&mut self) -> Result<Option<String>> {
        let frame = read_control_frame(&mut self.reader).map_err(|error| {
            CollabError::relay(format!("the relay control connection ended: {error}"))
        })?;
        Ok(frame
            .get("Connection")
            .and_then(Value::as_str)
            .map(str::to_string))
    }

    /// Accept one connection and pipe it to the local share listener.
    pub fn accept(&self, id: &str, local_port: u16) -> Result<()> {
        accept_tunnel(&self.config, id, local_port)
    }

    /// Serve connection requests until `stop` is set.
    pub fn run(&mut self, local_port: u16, stop: Arc<AtomicBool>) -> Result<()> {
        let _ = self.control.set_read_timeout(Some(Duration::from_secs(1)));
        while !stop.load(Ordering::Relaxed) {
            match read_control_frame(&mut self.reader) {
                Ok(frame) => {
                    if let Some(id) = frame.get("Connection").and_then(Value::as_str) {
                        let config = self.config.clone();
                        let id = id.to_string();
                        std::thread::spawn(move || {
                            let _ = accept_tunnel(&config, &id, local_port);
                        });
                    }
                }
                Err(error)
                    if matches!(
                        error.kind(),
                        std::io::ErrorKind::WouldBlock | std::io::ErrorKind::TimedOut
                    ) =>
                {
                    continue;
                }
                Err(error) => {
                    return Err(CollabError::relay(format!(
                        "the relay control connection ended: {error}"
                    )));
                }
            }
        }
        Ok(())
    }
}

/// Open a second connection, accept a visitor by id, and pipe it to
/// `127.0.0.1:local_port`.
pub fn accept_tunnel(config: &RelayConfig, id: &str, local_port: u16) -> Result<()> {
    let mut client = RelayClient::connect(config)?;
    write_control_frame(&mut client.control, &json!({ "Accept": id })).map_err(|error| {
        CollabError::relay(format!("could not accept the relay connection: {error}"))
    })?;
    let local = TcpStream::connect_timeout(
        &SocketAddr::from(([127, 0, 0, 1], local_port)),
        Duration::from_secs(3),
    )
    .map_err(|error| {
        CollabError::relay(format!(
            "the local share listener is not accepting: {error}"
        ))
    })?;
    let _ = local.set_nodelay(true);
    pipe(client.control, local)
}

/// Copy bytes both ways between two streams until both directions close.
pub fn pipe(a: TcpStream, b: TcpStream) -> Result<()> {
    let (mut a_reader, mut b_writer) = (a.try_clone()?, b.try_clone().map_err(CollabError::from)?);
    let (mut b_reader, mut a_writer) = (b, a);
    let up = std::thread::spawn(move || {
        let _ = std::io::copy(&mut a_reader, &mut b_writer);
        let _ = b_writer.shutdown(Shutdown::Write);
    });
    let _ = std::io::copy(&mut b_reader, &mut a_writer);
    let _ = a_writer.shutdown(Shutdown::Write);
    let _ = up.join();
    Ok(())
}

/// LRU-free helper used by the reachability module: an address is a relay
/// if its host part matches `config`.
pub fn is_relay_address(config: &RelayConfig, address: &str) -> bool {
    let (host, port) = split_address(address);
    host == config.host && port == config.port
}

fn split_address(address: &str) -> (String, u16) {
    if let Some(rest) = address.strip_prefix('[') {
        if let Some((host, tail)) = rest.split_once(']') {
            let port = tail
                .strip_prefix(':')
                .and_then(|digits| digits.parse().ok())
                .unwrap_or(0);
            return (host.to_string(), port);
        }
    }
    match address.rsplit_once(':') {
        Some((host, port)) => (host.to_string(), port.parse().unwrap_or(0)),
        None => (address.to_string(), 0),
    }
}

/// True when `host` is a private, loopback or link-local address, or a
/// carrier-grade NAT range. Kept here next to the relay helpers so callers can
/// label a connection without pulling in the reachability probes.
pub fn is_local_address(host: &str) -> bool {
    match host.parse::<IpAddr>() {
        Ok(IpAddr::V4(ip)) => reach::is_private_v4(&ip),
        Ok(IpAddr::V6(ip)) => {
            ip.is_loopback() || ip.is_unique_local() || ip.is_unicast_link_local()
        }
        Err(_) => false,
    }
}

#[cfg(test)]
mod tests {
    use std::io::{BufRead, Read, Write};
    use std::net::{TcpListener, TcpStream};
    use std::sync::atomic::AtomicBool;
    use std::time::Duration;

    use super::{
        RELAY_CONTROL_PORT, RelayClient, RelayConfig, is_local_address, relay_answer,
        relay_answer_bytes,
    };

    #[test]
    fn challenge_tag_matches_bore_scheme() {
        let tag = relay_answer("MyKineSecret", "11111111-2222-3333-4444-555555555555").unwrap();
        assert_eq!(
            tag,
            "dd6715e066ac25007d7d425e59c0864f58517c8bd56319594cd1b473b8e696e1"
        );
    }

    #[test]
    fn challenge_tag_differs_per_secret_and_challenge() {
        let a = relay_answer("one", "11111111-2222-3333-4444-555555555555").unwrap();
        let b = relay_answer("two", "11111111-2222-3333-4444-555555555555").unwrap();
        let c = relay_answer("one", "11111111-2222-3333-4444-666666666666").unwrap();
        assert_ne!(a, b);
        assert_ne!(a, c);
        assert_eq!(a.len(), 64);
        assert_eq!(
            relay_answer_bytes("MyKineSecret", &[0u8; 16]).unwrap(),
            relay_answer("MyKineSecret", "00000000-0000-0000-0000-000000000000").unwrap()
        );
    }

    #[test]
    fn challenge_tag_rejects_a_non_uuid() {
        assert!(relay_answer("s", "not-a-uuid").is_err());
        assert!(relay_answer("s", "").is_err());
    }

    #[test]
    fn relay_config_parses_host_and_port() {
        let config = RelayConfig::parse("relay.example.com:9000").unwrap();
        assert_eq!(config.host, "relay.example.com");
        assert_eq!(config.port, 9000);
        assert_eq!(config.secret, None);
        assert_eq!(config.address(), "relay.example.com:9000");

        let default = RelayConfig::parse("relay.example.com").unwrap();
        assert_eq!(default.port, RELAY_CONTROL_PORT);

        let ipv6 = RelayConfig::parse("[2001:db8::1]:7000").unwrap();
        assert_eq!(ipv6.host, "2001:db8::1");
        assert_eq!(ipv6.port, 7000);
        assert_eq!(ipv6.address(), "[2001:db8::1]:7000");

        assert_eq!(
            "relay.example.com:9000".parse::<RelayConfig>().unwrap(),
            config
        );
    }

    #[test]
    fn relay_config_refuses_garbage() {
        for bad in [
            "",
            ":",
            "host:",
            "host:0",
            "host:not-a-number",
            "[::1",
            "[::1]junk",
            "[::1]:0",
            "bad host:9000",
        ] {
            assert!(RelayConfig::parse(bad).is_err(), "{bad:?}");
        }
    }

    #[test]
    fn relay_config_secret_is_optional() {
        let config = RelayConfig::new("relay.example.com", 7835).with_secret("s3cret");
        assert_eq!(config.secret.as_deref(), Some("s3cret"));
        let empty = config.with_secret("");
        assert_eq!(empty.secret, None);
    }

    #[test]
    fn a_client_auths_and_opens_a_tunnel_over_loopback() {
        let listener = TcpListener::bind("127.0.0.1:0").unwrap();
        let port = listener.local_addr().unwrap().port();
        let challenge = "11111111-2222-3333-4444-555555555555";
        let expected = relay_answer("s3cret", challenge).unwrap();
        let server = std::thread::spawn(move || {
            let (mut stream, _) = listener.accept().unwrap();
            let mut reader = std::io::BufReader::new(stream.try_clone().unwrap());
            let mut frame = Vec::new();
            write_json(&mut stream, &format!(r#"{{"Challenge":"{challenge}"}}"#));
            reader.read_until(0, &mut frame).unwrap();
            let answered = String::from_utf8_lossy(&frame);
            assert!(
                answered.contains(&expected),
                "host answered with the expected HMAC: {answered}"
            );
            frame.clear();
            reader.read_until(0, &mut frame).unwrap();
            let hello = String::from_utf8_lossy(&frame);
            assert!(hello.contains("Hello"), "client asks for a tunnel: {hello}");
            write_json(&mut stream, r#"{"Hello":41234}"#);
        });
        let config = RelayConfig::new("127.0.0.1", port).with_secret("s3cret");
        let mut client = RelayClient::connect(&config).unwrap();
        assert_eq!(client.request_tunnel().unwrap(), 41234);
        assert_eq!(client.public_port(), Some(41234));
        assert_eq!(client.public_address().as_deref(), Some("127.0.0.1:41234"));
        server.join().unwrap();
    }

    fn write_json(stream: &mut TcpStream, text: &str) {
        stream.write_all(text.as_bytes()).unwrap();
        stream.write_all(&[0]).unwrap();
        stream.flush().unwrap();
    }

    #[test]
    fn pipe_copies_both_ways() {
        let echo = TcpListener::bind("127.0.0.1:0").unwrap();
        let echo_addr = echo.local_addr().unwrap();
        std::thread::spawn(move || {
            let (mut stream, _) = echo.accept().unwrap();
            let mut buffer = [0u8; 8];
            while let Ok(n) = stream.read(&mut buffer) {
                if n == 0 || stream.write_all(&buffer[..n]).is_err() {
                    break;
                }
            }
        });

        let (left, right) = loopback_pair();
        std::thread::spawn(move || {
            let local = TcpStream::connect(echo_addr).unwrap();
            let _ = super::pipe(right, local);
        });
        let mut left = left;
        left.set_read_timeout(Some(Duration::from_secs(2))).unwrap();
        left.write_all(b"hello").unwrap();
        let mut back = [0u8; 5];
        left.read_exact(&mut back).unwrap();
        assert_eq!(&back, b"hello");
    }

    fn loopback_pair() -> (TcpStream, TcpStream) {
        let listener = TcpListener::bind("127.0.0.1:0").unwrap();
        let addr = listener.local_addr().unwrap();
        let client = TcpStream::connect(addr).unwrap();
        let (server, _) = listener.accept().unwrap();
        (client, server)
    }

    #[test]
    fn local_addresses_are_recognised() {
        assert!(is_local_address("127.0.0.1"));
        assert!(is_local_address("192.168.1.4"));
        assert!(is_local_address("::1"));
        assert!(!is_local_address("relay.example.com"));
        assert!(!is_local_address("36.72.10.20"));
    }

    #[test]
    fn run_stops_when_asked() {
        let listener = TcpListener::bind("127.0.0.1:0").unwrap();
        let port = listener.local_addr().unwrap().port();
        let handle = std::thread::spawn(move || {
            let (mut stream, _) = listener.accept().unwrap();
            let mut reader = std::io::BufReader::new(stream.try_clone().unwrap());
            let mut frame = Vec::new();
            write_json(
                &mut stream,
                r#"{"Challenge":"11111111-2222-3333-4444-555555555555"}"#,
            );
            reader.read_until(0, &mut frame).unwrap();
            frame.clear();
            reader.read_until(0, &mut frame).unwrap();
            write_json(&mut stream, r#"{"Hello":40000}"#);
            std::thread::sleep(Duration::from_millis(1500));
        });
        let config = RelayConfig::new("127.0.0.1", port).with_secret("s");
        let mut client = RelayClient::start(config).unwrap();
        let stop = std::sync::Arc::new(AtomicBool::new(false));
        let stopper = stop.clone();
        std::thread::spawn(move || {
            std::thread::sleep(Duration::from_millis(200));
            stopper.store(true, std::sync::atomic::Ordering::Relaxed);
        });
        client.run(1, stop).unwrap();
        handle.join().unwrap();
    }
}
