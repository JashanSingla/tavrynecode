//! In-app updates from GitHub Releases.
//!
//! The updater reads the same release assets that the packaging scripts
//! publish. It fetches the latest stable release, compares versions, selects
//! the asset for the running package, verifies the download against
//! `SHA256SUMS.txt`, and hands the verified file to the platform installer.
//!
//! All network and installer work runs on a background worker. The
//! application core only receives a [`ReleaseInfo`] or an [`InstallOutcome`],
//! so a slow download can never block the UI.

use std::fs::{self, File};
use std::io::{BufWriter, Read, Write};
use std::path::{Path, PathBuf};
use std::process::Command;
use std::time::Duration;

use serde::Deserialize;
use sha2::{Digest, Sha256};

/// The version compiled into this build.
pub const CURRENT_VERSION: &str = env!("CARGO_PKG_VERSION");
/// The GitHub Releases endpoint for the latest stable release.
pub const RELEASES_API: &str =
    "https://api.github.com/repos/pjprogrammers/tavrynecode/releases/latest";
/// The checksum asset published with every release.
pub const CHECKSUMS_ASSET: &str = "SHA256SUMS.txt";

const USER_AGENT: &str = concat!("TavryneCode/", env!("CARGO_PKG_VERSION"));

/// A parsed `major.minor.patch` release version.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub struct Version {
    pub major: u64,
    pub minor: u64,
    pub patch: u64,
}

impl Version {
    /// Parse a release tag such as `v1.2.2`.
    ///
    /// A leading `v` and any pre-release or build suffix are ignored. Tags
    /// without all three numeric components are rejected.
    pub fn parse(text: &str) -> Option<Self> {
        let text = text.trim();
        let text = text.strip_prefix('v').unwrap_or(text);
        let core = text.split(['-', '+']).next().unwrap_or(text);
        let mut parts = core.split('.');
        let major = parts.next()?.parse().ok()?;
        let minor = parts.next()?.parse().ok()?;
        let patch = parts.next()?.parse().ok()?;
        if parts.next().is_some() {
            return None;
        }
        Some(Self {
            major,
            minor,
            patch,
        })
    }
}

impl std::fmt::Display for Version {
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(formatter, "{}.{}.{}", self.major, self.minor, self.patch)
    }
}

/// The version compiled into this build, or `0.0.0` if it cannot be parsed.
pub fn current_version() -> Version {
    Version::parse(CURRENT_VERSION).unwrap_or(Version {
        major: 0,
        minor: 0,
        patch: 0,
    })
}

/// One downloadable file attached to a release.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ReleaseAsset {
    pub name: String,
    pub url: String,
    pub size: u64,
}

/// The latest stable release and its assets.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ReleaseInfo {
    pub version: Version,
    pub tag: String,
    pub url: String,
    pub assets: Vec<ReleaseAsset>,
}

impl ReleaseInfo {
    pub fn asset(&self, name: &str) -> Option<&ReleaseAsset> {
        self.assets.iter().find(|asset| asset.name == name)
    }

    pub fn checksums(&self) -> Option<&ReleaseAsset> {
        self.asset(CHECKSUMS_ASSET)
    }
}

/// How this copy of Tavryne Code was installed.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PackageKind {
    MacBundle,
    WindowsSetup,
    AppImage,
    Debian,
    Tarball,
}

impl PackageKind {
    /// The primary release asset for this package, following the matrix in
    /// `docs/distribution.md`.
    pub fn asset_name(self, version: &Version) -> String {
        match self {
            Self::MacBundle => format!("TavryneCode-{version}-universal.zip"),
            Self::WindowsSetup => format!("TavryneCode-Setup-{version}-x64.exe"),
            Self::AppImage => format!("TavryneCode-{version}-Linux-x64.AppImage"),
            Self::Debian => format!("tavryne-code_{version}_amd64.deb"),
            Self::Tarball => format!("TavryneCode-{version}-Linux-x64.tar.gz"),
        }
    }
}

/// Detect the package that owns the running executable.
pub fn detect_package() -> PackageKind {
    #[cfg(target_os = "macos")]
    {
        PackageKind::MacBundle
    }

    #[cfg(target_os = "windows")]
    {
        PackageKind::WindowsSetup
    }

    #[cfg(target_os = "linux")]
    {
        if std::env::var_os("APPIMAGE").is_some_and(|value| !value.is_empty()) {
            return PackageKind::AppImage;
        }
        let debian_layout = std::env::current_exe()
            .ok()
            .and_then(|path| path.parent().map(Path::to_path_buf))
            .is_some_and(|parent| parent == Path::new("/usr/bin"))
            && Path::new("/usr/lib/tavryne-code/release.env").is_file();
        if debian_layout {
            PackageKind::Debian
        } else {
            PackageKind::Tarball
        }
    }

    #[cfg(not(any(target_os = "macos", target_os = "windows", target_os = "linux")))]
    {
        PackageKind::Tarball
    }
}

/// A verified update file waiting to be installed.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PreparedUpdate {
    pub path: PathBuf,
    pub version: Version,
    pub package: PackageKind,
}

/// A process to start after this one exits.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RestartCommand {
    pub program: PathBuf,
    pub args: Vec<String>,
}

/// What the platform installer did.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct InstallOutcome {
    pub message: String,
    pub restart: Option<RestartCommand>,
    /// Whether the shell should close this process now.
    pub quit: bool,
}

/// Errors produced while checking, downloading or installing an update.
#[derive(Debug, thiserror::Error)]
pub enum UpdateError {
    #[error("could not reach GitHub Releases: {0}")]
    Network(String),
    #[error("GitHub Releases returned an unexpected response: {0}")]
    Response(String),
    #[error("could not write the update: {0}")]
    Io(#[from] std::io::Error),
    #[error("release {0} does not include {1}")]
    MissingAsset(String, String),
    #[error("{0} has no entry in {CHECKSUMS_ASSET}")]
    MissingChecksum(String),
    #[error("the download failed verification: expected {expected}, got {actual}")]
    ChecksumMismatch { expected: String, actual: String },
    #[error("{0}")]
    Install(String),
}

#[derive(Deserialize)]
struct ReleaseJson {
    tag_name: String,
    html_url: String,
    #[serde(default)]
    draft: bool,
    #[serde(default)]
    prerelease: bool,
    #[serde(default)]
    assets: Vec<AssetJson>,
}

#[derive(Deserialize)]
struct AssetJson {
    name: String,
    browser_download_url: String,
    #[serde(default)]
    size: u64,
}

/// Parse the JSON returned by the GitHub Releases API.
pub fn parse_release(text: &str) -> Result<ReleaseInfo, UpdateError> {
    let release: ReleaseJson =
        serde_json::from_str(text).map_err(|error| UpdateError::Response(error.to_string()))?;
    if release.draft || release.prerelease {
        return Err(UpdateError::Response(
            "the latest release is a draft or pre-release".to_string(),
        ));
    }
    let version = Version::parse(&release.tag_name).ok_or_else(|| {
        UpdateError::Response(format!("unrecognised release tag {}", release.tag_name))
    })?;
    Ok(ReleaseInfo {
        version,
        tag: release.tag_name,
        url: release.html_url,
        assets: release
            .assets
            .into_iter()
            .map(|asset| ReleaseAsset {
                name: asset.name,
                url: asset.browser_download_url,
                size: asset.size,
            })
            .collect(),
    })
}

/// Fetch the latest stable release from GitHub.
pub fn fetch_latest_release() -> Result<ReleaseInfo, UpdateError> {
    let agent = agent();
    let response = agent
        .get(RELEASES_API)
        .set("User-Agent", USER_AGENT)
        .set("Accept", "application/vnd.github+json")
        .call()
        .map_err(|error| UpdateError::Network(error.to_string()))?;
    let text = response
        .into_string()
        .map_err(|error| UpdateError::Network(error.to_string()))?;
    parse_release(&text)
}

/// Pick the primary asset for this package from a release.
pub fn select_asset(
    release: &ReleaseInfo,
    package: PackageKind,
) -> Result<&ReleaseAsset, UpdateError> {
    let name = package.asset_name(&release.version);
    release
        .asset(&name)
        .ok_or_else(|| UpdateError::MissingAsset(release.tag.clone(), name))
}

/// Find the SHA-256 digest for `name` in a `SHA256SUMS.txt` file.
///
/// Both the GNU (`digest  name`) and BSD (`SHA256 (name) = digest`) layouts
/// are accepted, as well as entries prefixed with `*` or `./`.
pub fn checksum_for(sums: &str, name: &str) -> Option<String> {
    for line in sums.lines() {
        let line = line.trim();
        if line.is_empty() || line.starts_with('#') {
            continue;
        }

        // BSD format: SHA256 (file) = digest
        if let Some(rest) = line.strip_prefix("SHA256 (") {
            if let Some((file, digest)) = rest.split_once(") = ") {
                if file == name && is_digest(digest) {
                    return Some(digest.to_ascii_lowercase());
                }
            }
            continue;
        }

        let mut fields = line.split_whitespace();
        let Some(digest) = fields.next() else {
            continue;
        };
        let Some(file) = fields.next() else {
            continue;
        };
        let file = file.strip_prefix('*').unwrap_or(file);
        let file = file.strip_prefix("./").unwrap_or(file);
        if file == name && is_digest(digest) {
            return Some(digest.to_ascii_lowercase());
        }
    }
    None
}

fn is_digest(text: &str) -> bool {
    text.len() == 64 && text.chars().all(|character| character.is_ascii_hexdigit())
}

/// Download the primary asset for `package` and verify it.
pub fn download_release(
    release: &ReleaseInfo,
    package: PackageKind,
    directory: &Path,
    progress: impl FnMut(u64, u64),
) -> Result<PreparedUpdate, UpdateError> {
    let asset = select_asset(release, package)?;
    let checksums = release.checksums().ok_or_else(|| {
        UpdateError::MissingAsset(release.tag.clone(), CHECKSUMS_ASSET.to_string())
    })?;
    let agent = agent();
    let sums = fetch_text(&agent, checksums)?;
    let expected = checksum_for(&sums, &asset.name)
        .ok_or_else(|| UpdateError::MissingChecksum(asset.name.clone()))?;

    fs::create_dir_all(directory)?;
    let destination = directory.join(safe_file_name(&asset.name));
    let path = download_verified(&agent, asset, &expected, &destination, progress)?;
    Ok(PreparedUpdate {
        path,
        version: release.version,
        package,
    })
}

/// Install a verified update for the current platform.
pub fn install(prepared: &PreparedUpdate) -> Result<InstallOutcome, UpdateError> {
    match prepared.package {
        #[cfg(target_os = "macos")]
        PackageKind::MacBundle => install_macos(prepared),
        #[cfg(target_os = "windows")]
        PackageKind::WindowsSetup => install_windows(prepared),
        #[cfg(target_os = "linux")]
        PackageKind::AppImage => install_appimage(prepared),
        #[cfg(target_os = "linux")]
        PackageKind::Debian => install_debian(prepared),
        _ => Err(UpdateError::Install(format!(
            "This copy of Tavryne Code is not managed by a supported installer. \
             The verified update is at {}.",
            prepared.path.display()
        ))),
    }
}

fn agent() -> ureq::Agent {
    ureq::AgentBuilder::new()
        .timeout_connect(Duration::from_secs(15))
        .timeout_read(Duration::from_secs(60))
        .timeout_write(Duration::from_secs(30))
        .build()
}

fn fetch_text(agent: &ureq::Agent, asset: &ReleaseAsset) -> Result<String, UpdateError> {
    let response = agent
        .get(&asset.url)
        .set("User-Agent", USER_AGENT)
        .call()
        .map_err(|error| UpdateError::Network(error.to_string()))?;
    response
        .into_string()
        .map_err(|error| UpdateError::Network(error.to_string()))
}

fn download_verified(
    agent: &ureq::Agent,
    asset: &ReleaseAsset,
    expected: &str,
    destination: &Path,
    mut progress: impl FnMut(u64, u64),
) -> Result<PathBuf, UpdateError> {
    let mut temporary = destination.as_os_str().to_owned();
    temporary.push(".part");
    let temporary = PathBuf::from(temporary);
    let _ = fs::remove_file(&temporary);

    let response = agent
        .get(&asset.url)
        .set("User-Agent", USER_AGENT)
        .set("Accept", "application/octet-stream")
        .call()
        .map_err(|error| UpdateError::Network(error.to_string()))?;
    let total = response
        .header("Content-Length")
        .and_then(|value| value.parse::<u64>().ok())
        .unwrap_or(asset.size);
    let mut reader = response.into_reader();
    let mut writer = BufWriter::new(File::create(&temporary)?);
    let mut hasher = Sha256::new();
    let mut buffer = [0u8; 64 * 1024];
    let mut downloaded = 0u64;
    let mut reported = 0u64;

    loop {
        let read = reader.read(&mut buffer)?;
        if read == 0 {
            break;
        }
        hasher.update(&buffer[..read]);
        writer.write_all(&buffer[..read])?;
        downloaded += read as u64;
        if downloaded - reported >= 256 * 1024 {
            progress(downloaded, total);
            reported = downloaded;
        }
    }
    writer.flush()?;
    drop(writer);
    progress(downloaded, total);

    let actual = hex(&hasher.finalize());
    if !actual.eq_ignore_ascii_case(expected) {
        let _ = fs::remove_file(&temporary);
        return Err(UpdateError::ChecksumMismatch {
            expected: expected.to_string(),
            actual,
        });
    }
    // Windows refuses to rename over an existing file; a previous download
    // with the same asset name is stale and safe to replace.
    let _ = fs::remove_file(destination);
    fs::rename(&temporary, destination)?;
    Ok(destination.to_path_buf())
}

fn hex(bytes: &[u8]) -> String {
    use std::fmt::Write as _;

    let mut text = String::with_capacity(bytes.len() * 2);
    for byte in bytes {
        let _ = write!(text, "{byte:02x}");
    }
    text
}

fn safe_file_name(name: &str) -> String {
    Path::new(name)
        .file_name()
        .map(|name| name.to_string_lossy().into_owned())
        .filter(|name| !name.is_empty())
        .unwrap_or_else(|| "tavryne-update".to_string())
}

fn directory_is_writable(directory: &Path) -> bool {
    let probe = directory.join(format!(".tavryne-update-probe-{}", std::process::id()));
    match File::create(&probe) {
        Ok(_) => {
            let _ = fs::remove_file(&probe);
            true
        }
        Err(_) => false,
    }
}

#[cfg(target_os = "macos")]
fn install_macos(prepared: &PreparedUpdate) -> Result<InstallOutcome, UpdateError> {
    let executable = std::env::current_exe()?;
    if executable.to_string_lossy().contains("AppTranslocation") {
        return Err(UpdateError::Install(
            "Tavryne Code is running from a temporary location. Move it to \
             Applications, then try again."
                .to_string(),
        ));
    }
    let bundle = executable
        .ancestors()
        .find(|path| path.extension().is_some_and(|extension| extension == "app"))
        .ok_or_else(|| {
            UpdateError::Install(
                "Tavryne Code is not running from an application bundle.".to_string(),
            )
        })?
        .to_path_buf();
    let parent = bundle.parent().ok_or_else(|| {
        UpdateError::Install("The application bundle has no parent folder.".to_string())
    })?;
    if !directory_is_writable(parent) {
        return Err(UpdateError::Install(format!(
            "macOS did not allow writing to {}. Move Tavryne Code to Applications \
             and try again.",
            parent.display()
        )));
    }

    let workspace = std::env::temp_dir().join(format!("tavryne-update-{}", std::process::id()));
    let _ = fs::remove_dir_all(&workspace);
    fs::create_dir_all(&workspace)?;
    let status = Command::new("/usr/bin/ditto")
        .arg("-x")
        .arg("-k")
        .arg(&prepared.path)
        .arg(&workspace)
        .status()?;
    if !status.success() {
        let _ = fs::remove_dir_all(&workspace);
        return Err(UpdateError::Install(format!(
            "The downloaded archive could not be extracted (ditto exited with {status})."
        )));
    }
    let extracted = fs::read_dir(&workspace)?
        .filter_map(|entry| entry.ok().map(|entry| entry.path()))
        .find(|path| path.extension().is_some_and(|extension| extension == "app"))
        .ok_or_else(|| {
            UpdateError::Install("The update does not contain a Tavryne Code app.".to_string())
        })?;

    let staging = parent.join(".Tavryne Code.app.update");
    let backup = parent.join(".Tavryne Code.app.backup");
    let _ = fs::remove_dir_all(&staging);
    let _ = fs::remove_dir_all(&backup);
    let status = Command::new("/usr/bin/ditto")
        .arg(&extracted)
        .arg(&staging)
        .status()?;
    if !status.success() {
        let _ = fs::remove_dir_all(&staging);
        let _ = fs::remove_dir_all(&workspace);
        return Err(UpdateError::Install(format!(
            "The new application bundle could not be prepared (ditto exited with {status})."
        )));
    }

    fs::rename(&bundle, &backup)?;
    if let Err(error) = fs::rename(&staging, &bundle) {
        let _ = fs::rename(&backup, &bundle);
        let _ = fs::remove_dir_all(&workspace);
        return Err(UpdateError::Io(error));
    }
    let _ = fs::remove_dir_all(&backup);
    let _ = fs::remove_dir_all(&workspace);

    Ok(InstallOutcome {
        message: format!("Updated to Tavryne Code {}. Restarting…", prepared.version),
        restart: Some(RestartCommand {
            program: PathBuf::from("/usr/bin/open"),
            args: vec!["-n".to_string(), bundle.display().to_string()],
        }),
        quit: true,
    })
}

#[cfg(target_os = "windows")]
fn install_windows(prepared: &PreparedUpdate) -> Result<InstallOutcome, UpdateError> {
    Command::new(&prepared.path)
        .args([
            "/SILENT",
            "/CLOSEAPPLICATIONS",
            "/RESTARTAPPLICATIONS",
            "/NORESTART",
        ])
        .spawn()
        .map_err(|error| UpdateError::Install(format!("Could not start the installer: {error}")))?;
    Ok(InstallOutcome {
        message: "The installer is running. Tavryne Code will close when installation begins."
            .to_string(),
        restart: None,
        quit: false,
    })
}

#[cfg(target_os = "linux")]
fn install_appimage(prepared: &PreparedUpdate) -> Result<InstallOutcome, UpdateError> {
    let appimage = std::env::var_os("APPIMAGE")
        .map(PathBuf::from)
        .filter(|path| path.is_file())
        .ok_or_else(|| {
            UpdateError::Install(
                "The AppImage path is not available. Quit and replace the AppImage manually."
                    .to_string(),
            )
        })?;
    let target = appimage.canonicalize().unwrap_or(appimage);
    let parent = target
        .parent()
        .ok_or_else(|| UpdateError::Install("The AppImage has no parent folder.".to_string()))?;
    if !directory_is_writable(parent) {
        return Err(UpdateError::Install(format!(
            "The AppImage folder {} is not writable. The verified update is at {}.",
            parent.display(),
            prepared.path.display()
        )));
    }

    let name = target
        .file_name()
        .map(|name| name.to_string_lossy().into_owned())
        .unwrap_or_else(|| "tavryne.AppImage".to_string());
    let staging = target.with_file_name(format!(".{name}.update"));
    let _ = fs::remove_file(&staging);
    fs::copy(&prepared.path, &staging)?;
    set_executable(&staging)?;
    fs::rename(&staging, &target)?;
    let _ = fs::remove_file(&prepared.path);

    Ok(InstallOutcome {
        message: format!("Updated to Tavryne Code {}. Restarting…", prepared.version),
        restart: Some(RestartCommand {
            program: target,
            args: Vec::new(),
        }),
        quit: true,
    })
}

#[cfg(target_os = "linux")]
fn install_debian(prepared: &PreparedUpdate) -> Result<InstallOutcome, UpdateError> {
    let status = Command::new("pkexec")
        .arg("dpkg")
        .arg("-i")
        .arg(&prepared.path)
        .env("DEBIAN_FRONTEND", "noninteractive")
        .status();

    match status {
        Ok(status) if status.success() => {
            let executable = std::env::current_exe()?;
            let _ = fs::remove_file(&prepared.path);
            Ok(InstallOutcome {
                message: format!("Updated to Tavryne Code {}. Restarting…", prepared.version),
                restart: Some(RestartCommand {
                    program: executable,
                    args: Vec::new(),
                }),
                quit: true,
            })
        }
        Ok(status) => Err(UpdateError::Install(format!(
            "The package installer exited with {status}. The verified update is at {}.",
            prepared.path.display()
        ))),
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => {
            Err(UpdateError::Install(format!(
                "pkexec is not available. Install the verified update manually with: \
                 sudo dpkg -i {}",
                prepared.path.display()
            )))
        }
        Err(error) => Err(UpdateError::Install(format!(
            "Could not start the package installer: {error}. The verified update is at {}.",
            prepared.path.display()
        ))),
    }
}

#[cfg(unix)]
fn set_executable(path: &Path) -> Result<(), UpdateError> {
    use std::os::unix::fs::PermissionsExt;

    let mut permissions = fs::metadata(path)?.permissions();
    permissions.set_mode(0o755);
    fs::set_permissions(path, permissions)?;
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_release_tags() {
        assert_eq!(
            Version::parse("v1.2.2"),
            Some(Version {
                major: 1,
                minor: 2,
                patch: 2
            })
        );
        assert_eq!(
            Version::parse("1.10.0"),
            Some(Version {
                major: 1,
                minor: 10,
                patch: 0
            })
        );
        assert_eq!(
            Version::parse("v2.0.0-beta.1"),
            Some(Version {
                major: 2,
                minor: 0,
                patch: 0
            })
        );
        assert_eq!(Version::parse("1.2"), None);
        assert_eq!(Version::parse("not-a-version"), None);
    }

    #[test]
    fn compares_versions_numerically() {
        assert!(Version::parse("1.2.2") > Version::parse("1.2.1"));
        assert!(Version::parse("1.10.0") > Version::parse("1.9.9"));
        assert_eq!(Version::parse("1.2.1"), Version::parse("v1.2.1"));
    }

    #[test]
    fn asset_names_follow_the_package_matrix() {
        let version = Version::parse("1.2.2").unwrap();
        assert_eq!(
            PackageKind::MacBundle.asset_name(&version),
            "TavryneCode-1.2.2-universal.zip"
        );
        assert_eq!(
            PackageKind::WindowsSetup.asset_name(&version),
            "TavryneCode-Setup-1.2.2-x64.exe"
        );
        assert_eq!(
            PackageKind::AppImage.asset_name(&version),
            "TavryneCode-1.2.2-Linux-x64.AppImage"
        );
        assert_eq!(
            PackageKind::Debian.asset_name(&version),
            "tavryne-code_1.2.2_amd64.deb"
        );
        assert_eq!(
            PackageKind::Tarball.asset_name(&version),
            "TavryneCode-1.2.2-Linux-x64.tar.gz"
        );
    }

    #[test]
    fn reads_sha256sums_entries() {
        let digest = "a".repeat(64);
        let other = "b".repeat(64);
        let sums = format!(
            "{digest}  TavryneCode-1.2.2-Linux-x64.AppImage\n\
             {other} *tavryne-code_1.2.2_amd64.deb\n\
             SHA256 (TavryneCode-1.2.2-universal.zip) = {digest}\n"
        );

        assert_eq!(
            checksum_for(&sums, "TavryneCode-1.2.2-Linux-x64.AppImage"),
            Some(digest.clone())
        );
        assert_eq!(
            checksum_for(&sums, "tavryne-code_1.2.2_amd64.deb"),
            Some(other)
        );
        assert_eq!(
            checksum_for(&sums, "TavryneCode-1.2.2-universal.zip"),
            Some(digest)
        );
        assert_eq!(checksum_for(&sums, "missing.zip"), None);
    }

    #[test]
    fn rejects_malformed_checksums() {
        let sums = "not-a-digest  TavryneCode-1.2.2-Linux-x64.AppImage\n";
        assert_eq!(
            checksum_for(sums, "TavryneCode-1.2.2-Linux-x64.AppImage"),
            None
        );
    }

    #[test]
    fn parses_a_release_payload() {
        let json = r#"
        {
          "tag_name": "v1.2.2",
          "html_url": "https://github.com/pjprogrammers/tavrynecode/releases/tag/v1.2.2",
          "draft": false,
          "prerelease": false,
          "assets": [
            {
              "name": "SHA256SUMS.txt",
              "browser_download_url": "https://example.com/SHA256SUMS.txt",
              "size": 512
            },
            {
              "name": "TavryneCode-1.2.2-universal.zip",
              "browser_download_url": "https://example.com/TavryneCode-1.2.2-universal.zip",
              "size": 1024
            }
          ]
        }
        "#;

        let release = parse_release(json).unwrap();
        assert_eq!(release.version.to_string(), "1.2.2");
        assert_eq!(release.tag, "v1.2.2");
        assert_eq!(release.assets.len(), 2);
        assert!(release.checksums().is_some());
        assert!(release.asset("TavryneCode-1.2.2-universal.zip").is_some());
    }

    #[test]
    fn rejects_draft_and_prerelease_payloads() {
        let json = r#"{
          "tag_name": "v1.2.2",
          "html_url": "https://example.com",
          "draft": true,
          "prerelease": false,
          "assets": []
        }"#;
        assert!(parse_release(json).is_err());
    }
}
