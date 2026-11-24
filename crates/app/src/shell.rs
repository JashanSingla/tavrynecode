//! Registering Tavryne Code with the desktop's file manager.
//!
//! Linux gets a per-user desktop entry next to the package's own entry; Windows
//! gets per-user Explorer verbs. Both are reversible and touch only the current
//! user's profile.

use std::io;
#[cfg(target_os = "linux")]
use std::path::PathBuf;

/// The desktop entry id used by the packaging scripts.
#[cfg(target_os = "linux")]
const DESKTOP_ID: &str = "com.tavryne.tavrynecode.desktop";

/// MIME types the desktop entry claims. Kept in step with `packaging/linux`.
#[cfg(target_os = "linux")]
const MIME_TYPES: &str = "text/plain;text/x-rust;text/x-c;text/x-c++src;text/x-python;application/javascript;text/html;text/css;application/json;application/toml;application/x-yaml;text/markdown;application/x-shellscript;text/x-sql;text/x-r-source;inode/directory;";

/// Whether the current user can open files with Tavryne Code from the desktop.
pub fn is_registered() -> bool {
    #[cfg(target_os = "linux")]
    {
        user_desktop_path().is_some_and(|path| path.is_file())
            || PathBuf::from("/usr/share/applications")
                .join(DESKTOP_ID)
                .is_file()
    }
    #[cfg(windows)]
    {
        windows_query(r"Software\Classes\*\shell\TavryneCode")
    }
    #[cfg(not(any(target_os = "linux", windows)))]
    {
        false
    }
}

/// Add or remove the current user's file-manager entries.
pub fn set_registered(enabled: bool) -> io::Result<()> {
    #[cfg(target_os = "linux")]
    {
        linux_set_registered(enabled)
    }
    #[cfg(windows)]
    {
        windows_set_registered(enabled)
    }
    #[cfg(not(any(target_os = "linux", windows)))]
    {
        let _ = enabled;
        Err(io::Error::new(
            io::ErrorKind::Unsupported,
            "file-manager integration is not available on this platform",
        ))
    }
}

#[cfg(target_os = "linux")]
fn user_desktop_path() -> Option<PathBuf> {
    let base = std::env::var_os("XDG_DATA_HOME")
        .filter(|value| !value.is_empty())
        .map(PathBuf::from)
        .or_else(|| {
            std::env::var_os("HOME")
                .filter(|value| !value.is_empty())
                .map(|home| PathBuf::from(home).join(".local").join("share"))
        })?;
    Some(base.join("applications").join(DESKTOP_ID))
}

#[cfg(target_os = "linux")]
fn linux_set_registered(enabled: bool) -> io::Result<()> {
    let path = user_desktop_path().ok_or_else(|| {
        io::Error::new(
            io::ErrorKind::NotFound,
            "could not find the user application directory",
        )
    })?;
    if enabled {
        let executable = std::env::current_exe()?;
        let Some(parent) = path.parent() else {
            return Err(io::Error::new(
                io::ErrorKind::InvalidInput,
                "desktop entry has no parent directory",
            ));
        };
        std::fs::create_dir_all(parent)?;
        std::fs::write(&path, desktop_entry(&executable))?;
        refresh_desktop_database(parent);
        Ok(())
    } else if path.is_file() {
        std::fs::remove_file(&path)?;
        if let Some(parent) = path.parent() {
            refresh_desktop_database(parent);
        }
        Ok(())
    } else if PathBuf::from("/usr/share/applications")
        .join(DESKTOP_ID)
        .is_file()
    {
        Err(io::Error::new(
            io::ErrorKind::PermissionDenied,
            "the desktop entry was installed by the package",
        ))
    } else {
        Ok(())
    }
}

/// The per-user entry, kept free of filesystem access so it can be tested.
#[cfg(target_os = "linux")]
fn desktop_entry(executable: &std::path::Path) -> String {
    format!(
        "[Desktop Entry]\n\
         Type=Application\n\
         Name=Tavryne Code\n\
         Comment=A native, Rust-first code editor\n\
         Exec=\"{}\" %F\n\
         Icon=tavryne-code\n\
         Terminal=false\n\
         Categories=Development;TextEditor;\n\
         MimeType={MIME_TYPES}\n\
         StartupNotify=true\n\
         X-Tavryne-UserEntry=true\n",
        executable.display()
    )
}

#[cfg(target_os = "linux")]
fn refresh_desktop_database(dir: &std::path::Path) {
    let _ = std::process::Command::new("update-desktop-database")
        .arg(dir)
        .stdout(std::process::Stdio::null())
        .stderr(std::process::Stdio::null())
        .status();
}

#[cfg(windows)]
fn windows_query(key: &str) -> bool {
    std::process::Command::new("reg")
        .args(["query", &format!(r"HKCU\{key}"), "/ve"])
        .stdout(std::process::Stdio::null())
        .stderr(std::process::Stdio::null())
        .status()
        .is_ok_and(|status| status.success())
}

#[cfg(windows)]
fn windows_add(key: &str, name: &str, value: &str) -> io::Result<()> {
    let status = std::process::Command::new("reg")
        .args([
            "add",
            &format!(r"HKCU\{key}"),
            "/v",
            name,
            "/t",
            "REG_SZ",
            "/d",
            value,
            "/f",
        ])
        .status()?;
    if status.success() {
        Ok(())
    } else {
        Err(io::Error::other(format!("reg add failed for {key}")))
    }
}

#[cfg(windows)]
fn windows_set_registered(enabled: bool) -> io::Result<()> {
    let executable = std::env::current_exe()?;
    let exe = executable.display().to_string();
    let command = format!("\"{exe}\" \"%1\"");
    if enabled {
        for key in [
            r"Software\Classes\*\shell\TavryneCode",
            r"Software\Classes\Directory\shell\TavryneCode",
        ] {
            windows_add(key, "MUIVerb", "Open with Tavryne Code")?;
            windows_add(key, "Icon", &exe)?;
            windows_add(&format!(r"{key}\command"), "", &command)?;
        }
        let app = r"Software\Classes\Applications\tavrynecode.exe";
        windows_add(app, "FriendlyAppName", "Tavryne Code")?;
        windows_add(&format!(r"{app}\shell\open\command"), "", &command)?;
        Ok(())
    } else {
        for key in [
            r"Software\Classes\*\shell\TavryneCode",
            r"Software\Classes\Directory\shell\TavryneCode",
            r"Software\Classes\Applications\tavrynecode.exe",
        ] {
            // Deleting a key that is already absent is fine.
            let _ = std::process::Command::new("reg")
                .args(["delete", &format!(r"HKCU\{key}"), "/f"])
                .status();
        }
        Ok(())
    }
}

#[cfg(all(test, target_os = "linux"))]
mod tests {
    use super::{DESKTOP_ID, desktop_entry};

    #[test]
    fn desktop_entry_opens_files_with_this_executable() {
        let text = desktop_entry(std::path::Path::new("/opt/tavryne code/tavryne"));
        assert!(text.starts_with("[Desktop Entry]"));
        assert!(text.contains("Name=Tavryne Code"));
        assert!(text.contains("Exec=\"/opt/tavryne code/tavryne\" %F"));
        assert!(text.contains("Terminal=false"));
        assert!(text.contains("text/x-rust"));
        assert!(text.ends_with('\n'));
        assert!(DESKTOP_ID.ends_with(".desktop"));
    }
}
