//! The framed JSON protocol spoken between the editor and a remote helper.
//!
//! Every message is a frame: one kind byte, a little-endian `u32` length and
//! that many payload bytes. JSON frames carry a [`Request`] or [`Response`];
//! byte frames carry file contents or the body of a write.

use std::io::{self, ErrorKind, Read, Write};

use serde::{Deserialize, Serialize};

/// The protocol revision this crate speaks.
pub const PROTOCOL_VERSION: u32 = 3;

/// A frame carrying UTF-8 JSON.
pub const FRAME_JSON: u8 = 0;

/// A frame carrying raw bytes. A body frame always follows a JSON frame.
pub const FRAME_BYTES: u8 = 1;

/// The largest payload either side accepts: 16 MiB.
pub const MAX_FRAME_BYTES: usize = 16 * 1024 * 1024;

/// One operation the editor can ask a remote helper to perform.
#[derive(Serialize, Deserialize, Debug, PartialEq, Eq, Clone)]
#[serde(tag = "m", rename_all = "snake_case")]
pub enum Request {
    /// Introduce the client and report protocol, build and home directory.
    Hello,
    /// List the immediate children of a directory.
    List { path: String },
    /// Walk a tree and return the files under it.
    Scan { root: String, max: usize },
    /// Read at most `limit` bytes of a file.
    Read { path: String, limit: u64 },
    /// Write the byte frame that follows. `crlf` converts newlines first.
    Write { path: String, crlf: bool },
    /// Report metadata for a path, even when it does not exist.
    Stat { path: String },
    /// Search a tree for a literal query.
    Search {
        root: String,
        query: String,
        match_case: bool,
        whole_word: bool,
    },
    /// Run `git` in `cwd`, optionally feeding `input` on stdin.
    Git {
        cwd: String,
        args: Vec<String>,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        input: Option<String>,
    },
    /// Check that the helper is alive.
    Ping,
}

/// The answer to every request.
#[derive(Serialize, Deserialize, Debug, Default, PartialEq, Clone)]
pub struct Response {
    /// Whether the request succeeded.
    pub ok: bool,
    /// A human-readable reason when it did not.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub error: Option<String>,
    /// The JSON payload of a successful request, when it has one.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub json: Option<serde_json::Value>,
}

impl Response {
    /// A failed response carrying `message`.
    pub fn error(message: impl Into<String>) -> Self {
        Self {
            ok: false,
            error: Some(message.into()),
            json: None,
        }
    }

    /// A successful response carrying a serializable value.
    pub fn json(value: impl Serialize) -> Self {
        match serde_json::to_value(value) {
            Ok(json) => Self {
                ok: true,
                error: None,
                json: Some(json),
            },
            Err(error) => Self::error(error.to_string()),
        }
    }

    /// A successful response whose payload is the byte frame that follows.
    pub fn bytes() -> Self {
        Self {
            ok: true,
            error: None,
            json: None,
        }
    }
}

/// One child of a directory listing.
#[derive(Serialize, Deserialize, Debug, PartialEq, Eq, Clone)]
pub struct DirEntry {
    /// The file name without its parent path.
    pub name: String,
    /// Whether the entry is a directory.
    pub is_dir: bool,
    /// Size in bytes; zero for directories.
    pub len: u64,
}

/// Metadata for a path, with defaults when it does not exist.
#[derive(Serialize, Deserialize, Debug, PartialEq, Eq, Clone, Copy, Default)]
pub struct Stat {
    /// Whether anything exists at the path.
    pub exists: bool,
    /// Whether it is a directory.
    pub is_dir: bool,
    /// Whether it is a regular file.
    pub is_file: bool,
    /// Size in bytes.
    pub len: u64,
}

/// The answer to [`Request::Hello`].
#[derive(Serialize, Deserialize, Debug, PartialEq, Eq, Clone)]
pub struct Hello {
    /// The protocol revision the helper speaks.
    pub protocol: u32,
    /// The helper build string.
    pub build: String,
    /// The helper platform, such as `linux-x86_64`.
    pub platform: String,
    /// The helper user's home directory.
    pub home: String,
}

/// One matching line in a search result.
#[derive(Serialize, Deserialize, Debug, PartialEq, Eq, Clone)]
pub struct HitWire {
    /// The one-based line number.
    pub line: u32,
    /// A shortened preview of the matching line.
    pub text: String,
}

/// Every hit inside one file.
#[derive(Serialize, Deserialize, Debug, PartialEq, Eq, Clone)]
pub struct FileHitsWire {
    /// The absolute path of the file.
    pub path: String,
    /// The matching lines, in file order.
    pub hits: Vec<HitWire>,
}

/// A whole search result.
#[derive(Serialize, Deserialize, Debug, Default, PartialEq, Eq, Clone)]
pub struct SearchWire {
    /// Files that matched, in traversal order.
    pub files: Vec<FileHitsWire>,
    /// The total number of matching lines.
    pub total: usize,
    /// Whether the search stopped at the hit limit.
    pub truncated: bool,
}

/// The result of a Git command.
#[derive(Serialize, Deserialize, Debug, PartialEq, Eq, Clone)]
pub struct GitWire {
    /// Whether Git exited successfully.
    pub success: bool,
    /// Standard output, lossily decoded.
    pub stdout: String,
    /// Standard error, lossily decoded.
    pub stderr: String,
}

/// Write one frame and flush it.
///
/// Payloads larger than [`MAX_FRAME_BYTES`] are rejected instead of being
/// truncated or fragmented.
pub fn write_frame(out: &mut impl Write, kind: u8, payload: &[u8]) -> io::Result<()> {
    if payload.len() > MAX_FRAME_BYTES {
        return Err(io::Error::new(
            ErrorKind::InvalidInput,
            format!(
                "frame of {} bytes exceeds the {MAX_FRAME_BYTES} byte limit",
                payload.len()
            ),
        ));
    }
    let len = u32::try_from(payload.len())
        .map_err(|_| io::Error::new(ErrorKind::InvalidInput, "frame length does not fit a u32"))?;
    out.write_all(&[kind])?;
    out.write_all(&len.to_le_bytes())?;
    out.write_all(payload)?;
    out.flush()
}

/// Read one frame, or `None` when the stream ends cleanly between frames.
///
/// A partial header or a partial payload is reported as `UnexpectedEof` so a
/// truncated connection is never mistaken for a clean close. A declared length
/// above [`MAX_FRAME_BYTES`] is rejected before allocating.
pub fn read_frame(input: &mut impl Read) -> io::Result<Option<(u8, Vec<u8>)>> {
    let mut head = [0u8; 5];
    let mut filled = 0;
    while filled < head.len() {
        match input.read(&mut head[filled..]) {
            Ok(0) => {
                return if filled == 0 {
                    Ok(None)
                } else {
                    Err(io::Error::new(
                        ErrorKind::UnexpectedEof,
                        "the frame header ended early",
                    ))
                };
            }
            Ok(n) => filled += n,
            Err(e) if e.kind() == ErrorKind::Interrupted => {}
            Err(e) => return Err(e),
        }
    }

    let kind = head[0];
    let len = u32::from_le_bytes([head[1], head[2], head[3], head[4]]) as usize;
    if len > MAX_FRAME_BYTES {
        return Err(io::Error::new(
            ErrorKind::InvalidData,
            format!("frame of {len} bytes exceeds the {MAX_FRAME_BYTES} byte limit"),
        ));
    }

    let mut payload = vec![0u8; len];
    input.read_exact(&mut payload).map_err(|e| {
        if e.kind() == ErrorKind::UnexpectedEof {
            io::Error::new(ErrorKind::UnexpectedEof, "the frame payload ended early")
        } else {
            e
        }
    })?;
    Ok(Some((kind, payload)))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn frames_round_trip() {
        let mut buf = Vec::new();
        write_frame(&mut buf, FRAME_JSON, br#"{"m":"ping"}"#).unwrap();
        write_frame(&mut buf, FRAME_BYTES, &[0, 1, 2, 255]).unwrap();
        let mut cursor = std::io::Cursor::new(buf);
        let (k, p) = read_frame(&mut cursor).unwrap().unwrap();
        assert_eq!(
            (k, p.as_slice()),
            (FRAME_JSON, br#"{"m":"ping"}"#.as_slice())
        );
        let (k, p) = read_frame(&mut cursor).unwrap().unwrap();
        assert_eq!((k, p), (FRAME_BYTES, vec![0, 1, 2, 255]));
        assert!(read_frame(&mut cursor).unwrap().is_none());
    }

    #[test]
    fn an_empty_stream_is_a_clean_eof_and_a_short_header_is_not() {
        assert!(
            read_frame(&mut std::io::Cursor::new(Vec::new()))
                .unwrap()
                .is_none()
        );
        let err = read_frame(&mut std::io::Cursor::new(vec![FRAME_JSON, 1])).unwrap_err();
        assert_eq!(err.kind(), ErrorKind::UnexpectedEof);
        let mut body = vec![FRAME_BYTES];
        body.extend_from_slice(&8u32.to_le_bytes());
        body.extend_from_slice(b"short");
        let err = read_frame(&mut std::io::Cursor::new(body)).unwrap_err();
        assert_eq!(err.kind(), ErrorKind::UnexpectedEof);
    }

    #[test]
    fn an_oversized_frame_is_rejected_before_it_is_allocated() {
        let mut header = vec![FRAME_BYTES];
        header.extend_from_slice(&u32::try_from(MAX_FRAME_BYTES + 1).unwrap().to_le_bytes());
        let err = read_frame(&mut std::io::Cursor::new(header)).unwrap_err();
        assert_eq!(err.kind(), ErrorKind::InvalidData);

        let too_big = vec![0u8; MAX_FRAME_BYTES + 1];
        let err = write_frame(&mut Vec::new(), FRAME_BYTES, &too_big).unwrap_err();
        assert_eq!(err.kind(), ErrorKind::InvalidInput);
    }

    #[test]
    fn requests_use_a_tag_and_snake_case() {
        let json = serde_json::to_string(&Request::Read {
            path: "/a".into(),
            limit: 9,
        })
        .unwrap();
        assert_eq!(json, r#"{"m":"read","path":"/a","limit":9}"#);
        let back: Request = serde_json::from_str(r#"{"m":"ping"}"#).unwrap();
        assert_eq!(back, Request::Ping);
        let scan: Request = serde_json::from_str(r#"{"m":"scan","root":"/a","max":10}"#).unwrap();
        assert_eq!(
            scan,
            Request::Scan {
                root: "/a".into(),
                max: 10
            }
        );
    }

    #[test]
    fn git_requests_carry_input_only_when_there_is_some() {
        let with = Request::Git {
            cwd: "/r".into(),
            args: vec!["commit".into()],
            input: Some("hi\n".into()),
        };
        assert_eq!(
            serde_json::to_string(&with).unwrap(),
            r#"{"m":"git","cwd":"/r","args":["commit"],"input":"hi\n"}"#
        );
        let without = Request::Git {
            cwd: "/r".into(),
            args: vec!["status".into()],
            input: None,
        };
        assert_eq!(
            serde_json::to_string(&without).unwrap(),
            r#"{"m":"git","cwd":"/r","args":["status"]}"#
        );
    }

    #[test]
    fn a_server_error_keeps_its_message() {
        let r = Response::error("no such file");
        let json = serde_json::to_string(&r).unwrap();
        assert_eq!(json, r#"{"ok":false,"error":"no such file"}"#);
    }

    #[test]
    fn an_empty_body_frame_is_still_a_frame() {
        let mut buf = Vec::new();
        write_frame(&mut buf, FRAME_BYTES, b"").unwrap();
        let (kind, payload) = read_frame(&mut std::io::Cursor::new(buf)).unwrap().unwrap();
        assert_eq!((kind, payload), (FRAME_BYTES, Vec::new()));
    }
}
