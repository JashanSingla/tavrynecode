//! Windows Subsystem for Linux discovery and path conversion.
//!
//! On a Windows client a WSL distribution is reachable both through its Linux
//! paths (`/home/me/proj`) and through a UNC share
//! (`\\wsl.localhost\Ubuntu\home\me\proj`). These helpers convert between the
//! two spellings. On every other platform the module compiles unchanged and
//! simply reports that WSL is not available.

use std::path::{Path, PathBuf};
use std::process::Command;

/// A WSL distribution rooted at a Linux path.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct WslTarget {
    /// The distribution name, as `wsl.exe -l -q` prints it.
    pub distro: String,
    /// The root inside the distribution, always with forward slashes.
    pub linux_root: String,
    /// The same root spelled as a `\\wsl.localhost` share.
    pub unc_root: PathBuf,
}

impl WslTarget {
    /// Build a target from a distribution and a Linux root.
    pub fn new(distro: &str, linux_root: &str) -> Self {
        Self {
            distro: distro.to_string(),
            linux_root: linux_root.to_string(),
            unc_root: PathBuf::from(wsl_to_windows(distro, linux_root)),
        }
    }

    /// Parse a `\\wsl.localhost\Distro\path` or `\\wsl$\Distro\path` share.
    pub fn from_path(path: &Path) -> Option<Self> {
        let (distro, linux_root) = windows_to_wsl(&path.to_string_lossy())?;
        let unc_root = PathBuf::from(wsl_to_windows(&distro, &linux_root));
        Some(Self {
            distro,
            linux_root,
            unc_root,
        })
    }

    /// Convert a Windows UNC path inside this distribution to a Linux path.
    ///
    /// Returns `None` for a path in another distribution or a non-WSL path.
    pub fn linux_path(&self, path: &Path) -> Option<String> {
        let (distro, linux) = windows_to_wsl(&path.to_string_lossy())?;
        distro.eq_ignore_ascii_case(&self.distro).then_some(linux)
    }

    /// Convert a Linux path to the UNC share for this distribution.
    pub fn unc_path(&self, linux: &str) -> PathBuf {
        PathBuf::from(wsl_to_windows(&self.distro, linux))
    }
}

/// Whether `wsl.exe` is present and answers on this machine.
///
/// Always `false` off Windows, without running any process.
pub fn wsl_available() -> bool {
    #[cfg(windows)]
    let available = Command::new("wsl.exe")
        .args(["-l", "-q"])
        .output()
        .map(|out| out.status.success())
        .unwrap_or(false);
    #[cfg(not(windows))]
    let available = false;
    available
}

/// The installed WSL distributions, in the order `wsl.exe -l -q` reports them.
///
/// Returns an empty list when WSL is unavailable or the command fails.
pub fn wsl_distros() -> Vec<String> {
    if !wsl_available() {
        return Vec::new();
    }
    match Command::new("wsl.exe").args(["-l", "-q"]).output() {
        Ok(out) if out.status.success() => parse_distros(&out.stdout),
        _ => Vec::new(),
    }
}

/// Parse the bytes of `wsl.exe -l -q` output into distribution names.
///
/// WSL writes UTF-16LE (often with a BOM), so this accepts UTF-16LE, UTF-16BE
/// and plain UTF-8 output alike. Blank lines and a leading BOM are ignored.
pub fn parse_distros(output: &[u8]) -> Vec<String> {
    decode_output(output)
        .lines()
        .map(|line| {
            line.trim_matches(|c: char| c == '\u{feff}' || c == '\0')
                .trim()
        })
        .filter(|line| !line.is_empty())
        .map(str::to_string)
        .collect()
}

/// Convert a Windows UNC path to `(distro, linux_path)`.
///
/// Both `\\wsl.localhost\...`, `\\wsl$\...` and the `\\?\UNC\` long form are
/// accepted, with either separator. A Windows drive or an ordinary network
/// share is not WSL and yields `None`.
pub fn windows_to_wsl(path: &str) -> Option<(String, String)> {
    let text = path.replace('/', "\\");
    let text = match strip_prefix_ignore_ascii_case(&text, r"\\?\UNC\") {
        Some(rest) => format!(r"\\{rest}"),
        None => text,
    };
    let rest = text.strip_prefix(r"\\")?;
    let (host, after) = rest.split_once('\\').unwrap_or((rest, ""));
    if !host.eq_ignore_ascii_case("wsl.localhost") && !host.eq_ignore_ascii_case("wsl$") {
        return None;
    }
    let (distro, tail) = after.split_once('\\').unwrap_or((after, ""));
    if distro.is_empty() {
        return None;
    }
    let tail = tail.trim_matches('\\');
    let linux = if tail.is_empty() {
        "/".to_string()
    } else {
        format!("/{}", tail.replace('\\', "/"))
    };
    Some((distro.to_string(), linux))
}

/// Convert a Linux path inside `distro` to its `\\wsl.localhost` share.
pub fn wsl_to_windows(distro: &str, linux: &str) -> String {
    let tail = linux.trim_matches('/').replace('/', "\\");
    if tail.is_empty() {
        format!(r"\\wsl.localhost\{distro}")
    } else {
        format!(r"\\wsl.localhost\{distro}\{tail}")
    }
}

fn decode_output(bytes: &[u8]) -> String {
    if let Some(rest) = bytes.strip_prefix(&[0xFF, 0xFE]) {
        return decode_utf16(rest);
    }
    if let Some(rest) = bytes.strip_prefix(&[0xFE, 0xFF]) {
        let units: Vec<u16> = rest
            .chunks_exact(2)
            .map(|pair| u16::from_be_bytes([pair[0], pair[1]]))
            .collect();
        return String::from_utf16_lossy(&units);
    }
    if looks_utf16le(bytes) {
        return decode_utf16(bytes);
    }
    String::from_utf8_lossy(bytes).into_owned()
}

fn decode_utf16(bytes: &[u8]) -> String {
    let units: Vec<u16> = bytes
        .chunks_exact(2)
        .map(|pair| u16::from_le_bytes([pair[0], pair[1]]))
        .collect();
    String::from_utf16_lossy(&units)
        .trim_start_matches('\u{feff}')
        .to_string()
}

fn looks_utf16le(bytes: &[u8]) -> bool {
    let pairs = bytes.len() / 2;
    if pairs == 0 {
        return false;
    }
    let zero_high = bytes.chunks_exact(2).filter(|pair| pair[1] == 0).count();
    zero_high * 2 >= pairs
}

fn strip_prefix_ignore_ascii_case<'a>(value: &'a str, prefix: &str) -> Option<&'a str> {
    value
        .get(..prefix.len())
        .filter(|head| head.eq_ignore_ascii_case(prefix))
        .map(|_| &value[prefix.len()..])
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn reads_both_unc_forms() {
        for p in [
            r"\\wsl.localhost\Ubuntu\home\me\proj",
            r"\\wsl$\Ubuntu\home\me\proj",
            r"\\?\UNC\wsl.localhost\Ubuntu\home\me\proj",
        ] {
            let target = WslTarget::from_path(Path::new(p)).expect(p);
            assert_eq!(target.distro, "Ubuntu");
            assert_eq!(target.linux_root, "/home/me/proj");
            assert_eq!(
                target.unc_root,
                PathBuf::from(r"\\wsl.localhost\Ubuntu\home\me\proj")
            );
        }
    }

    #[test]
    fn a_distro_name_may_have_dots_and_dashes() {
        for (p, distro) in [
            (r"\\wsl.localhost\Ubuntu-22.04\home\me\proj", "Ubuntu-22.04"),
            (r"\\wsl$\Ubuntu-22.04\home\me\proj", "Ubuntu-22.04"),
            (r"\\wsl.localhost\my.distro\home\me", "my.distro"),
            (
                r"\\wsl.localhost\Debian-12-bookworm\srv\app",
                "Debian-12-bookworm",
            ),
        ] {
            let target = WslTarget::from_path(Path::new(p)).expect(p);
            assert_eq!(target.distro, distro, "{p}");
            assert_eq!(
                target.linux_path(Path::new(p)).as_deref(),
                Some(target.linux_root.as_str()),
                "{p}"
            );
        }
        let target =
            WslTarget::from_path(Path::new(r"\\wsl.localhost\Ubuntu-22.04\home\me")).unwrap();
        assert_eq!(target.linux_root, "/home/me");
        assert_eq!(
            target.unc_path("/home/me"),
            PathBuf::from(r"\\wsl.localhost\Ubuntu-22.04\home\me")
        );
    }

    #[test]
    fn the_distro_root_is_slash() {
        let target = WslTarget::from_path(Path::new(r"\\wsl.localhost\Ubuntu")).unwrap();
        assert_eq!(target.linux_root, "/");
        assert_eq!(
            target.unc_path("/"),
            PathBuf::from(r"\\wsl.localhost\Ubuntu")
        );
    }

    #[test]
    fn a_windows_drive_is_not_wsl() {
        assert!(WslTarget::from_path(Path::new(r"C:\Users\me\proj")).is_none());
        assert!(WslTarget::from_path(Path::new(r"\\server\share\proj")).is_none());
        assert!(windows_to_wsl(r"C:\Users\me").is_none());
        assert!(windows_to_wsl(r"\\server\share").is_none());
    }

    #[test]
    fn a_new_target_builds_its_unc_root() {
        let target = WslTarget::new("Ubuntu", "/home/me/proj");
        assert_eq!(
            target.unc_root,
            PathBuf::from(r"\\wsl.localhost\Ubuntu\home\me\proj")
        );
        assert_eq!(
            WslTarget::new("Ubuntu", "/").unc_root,
            PathBuf::from(r"\\wsl.localhost\Ubuntu")
        );
    }

    #[test]
    fn paths_round_trip() {
        let target = WslTarget::from_path(Path::new(r"\\wsl.localhost\Ubuntu\home\me")).unwrap();
        assert_eq!(
            target
                .linux_path(Path::new(r"\\wsl.localhost\Ubuntu\home\me\a\b.rs"))
                .as_deref(),
            Some("/home/me/a/b.rs")
        );
        assert_eq!(
            target.unc_path("/home/me/a/b.rs"),
            PathBuf::from(r"\\wsl.localhost\Ubuntu\home\me\a\b.rs")
        );
        assert!(
            target
                .linux_path(Path::new(r"\\wsl.localhost\Debian\home\me"))
                .is_none()
        );
        assert_eq!(
            wsl_to_windows("Ubuntu", "/home/me/a b.rs"),
            r"\\wsl.localhost\Ubuntu\home\me\a b.rs"
        );
    }

    #[test]
    fn forward_slashes_and_mixed_separators_are_accepted() {
        for p in [
            r"//wsl.localhost/Ubuntu/home/me/proj",
            r"\\wsl.localhost\Ubuntu/home/me/proj",
            r"//wsl$/Ubuntu/home/me/proj",
            r"//?/UNC/wsl.localhost/Ubuntu/home/me/proj",
            r"//?/unc/wsl.localhost/Ubuntu/home/me/proj",
        ] {
            let target = WslTarget::from_path(Path::new(p)).expect(p);
            assert_eq!(target.distro, "Ubuntu", "{p}");
            assert_eq!(target.linux_root, "/home/me/proj", "{p}");
            assert_eq!(
                target.unc_root,
                PathBuf::from(r"\\wsl.localhost\Ubuntu\home\me\proj"),
                "{p}"
            );
        }
        assert_eq!(
            windows_to_wsl(r"//wsl.localhost/Ubuntu").unwrap(),
            ("Ubuntu".to_string(), "/".to_string())
        );
    }

    #[test]
    fn trailing_slashes_and_distro_case_still_round_trip() {
        for p in [
            r"\\wsl.localhost\Ubuntu\home\me\\",
            r"//wsl.localhost/Ubuntu/home/me/",
        ] {
            let target = WslTarget::from_path(Path::new(p)).expect(p);
            assert_eq!(target.linux_root, "/home/me", "{p}");
        }
        let target = WslTarget::new("Ubuntu", "/home/me");
        for p in [
            r"\\wsl.localhost\ubuntu\home\me\a.rs",
            r"\\wsl$\Ubuntu\home\me\a.rs",
            r"\\?\UNC\wsl.localhost\Ubuntu\home\me\a.rs",
            r"\\?\UNC\wsl$\Ubuntu\home\me\a.rs",
        ] {
            assert_eq!(
                target.linux_path(Path::new(p)).as_deref(),
                Some("/home/me/a.rs"),
                "{p}"
            );
        }
        assert_eq!(
            target.unc_path("/home/me/my file.rs"),
            PathBuf::from(r"\\wsl.localhost\Ubuntu\home\me\my file.rs")
        );
    }

    #[test]
    fn the_distro_list_is_utf16() {
        let bytes = [
            0x55, 0x00, 0x62, 0x00, 0x75, 0x00, 0x6e, 0x00, 0x74, 0x00, 0x75, 0x00, 0x0d, 0x00,
            0x0a, 0x00,
        ];
        assert_eq!(decode_utf16(&bytes), "Ubuntu\r\n");
        assert_eq!(parse_distros(&bytes), vec!["Ubuntu".to_string()]);
    }

    #[test]
    fn the_distro_list_also_reads_utf8_and_a_bom() {
        let mut with_bom = vec![0xFF, 0xFE];
        with_bom.extend_from_slice(&[
            0x55, 0x00, 0x62, 0x00, 0x75, 0x00, 0x6e, 0x00, 0x74, 0x00, 0x75, 0x00, 0x0d, 0x00,
            0x0a, 0x00, 0x44, 0x00, 0x65, 0x00, 0x62, 0x00, 0x69, 0x00, 0x61, 0x00, 0x6e, 0x00,
        ]);
        assert_eq!(
            parse_distros(&with_bom),
            vec!["Ubuntu".to_string(), "Debian".to_string()]
        );
        assert_eq!(
            parse_distros(b"Ubuntu\nDebian\n"),
            vec!["Ubuntu".to_string(), "Debian".to_string()]
        );
        assert!(parse_distros(b"  \r\n\0\0").is_empty());
    }

    #[cfg(not(windows))]
    #[test]
    fn wsl_is_absent_off_windows() {
        assert!(!wsl_available());
        assert!(wsl_distros().is_empty());
    }
}
