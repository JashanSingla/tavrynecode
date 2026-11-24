use std::io::{Read, Write};
use std::path::PathBuf;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex, MutexGuard};
use std::thread;

use alacritty_terminal::event::{Event, EventListener};
use alacritty_terminal::grid::Dimensions;
use alacritty_terminal::grid::Scroll;
use alacritty_terminal::term::cell::Flags;
use alacritty_terminal::term::{Config, Term, TermMode};
use alacritty_terminal::vte::ansi::{Processor, StdSyncHandler};
use portable_pty::{Child, CommandBuilder, MasterPty, native_pty_system};

use crate::error::{Result, TerminalError};
use crate::input::{KeyModifiers, TerminalKey, TerminalModes, encode_key};
use crate::inspect::CwdScanner;
use crate::size::TerminalSize;
use crate::snapshot::TerminalSnapshot;

type SharedWriter = Arc<Mutex<Box<dyn Write + Send>>>;

/// How to start a terminal session.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct TerminalOptions {
    pub shell: Option<PathBuf>,
    pub args: Vec<String>,
    pub working_directory: Option<PathBuf>,
    pub size: TerminalSize,
    pub scrollback: usize,
    pub env: Vec<(String, String)>,
}

impl Default for TerminalOptions {
    fn default() -> Self {
        Self {
            shell: None,
            args: Vec::new(),
            working_directory: None,
            size: TerminalSize::default(),
            scrollback: 10_000,
            env: Vec::new(),
        }
    }
}

impl TerminalOptions {
    pub fn with_shell(mut self, shell: impl Into<PathBuf>) -> Self {
        self.shell = Some(shell.into());
        self
    }

    pub fn with_args<I, S>(mut self, args: I) -> Self
    where
        I: IntoIterator<Item = S>,
        S: Into<String>,
    {
        self.args = args.into_iter().map(Into::into).collect();
        self
    }

    pub fn with_working_directory(mut self, directory: impl Into<PathBuf>) -> Self {
        self.working_directory = Some(directory.into());
        self
    }

    pub fn with_size(mut self, size: TerminalSize) -> Self {
        self.size = size;
        self
    }

    pub fn with_scrollback(mut self, lines: usize) -> Self {
        self.scrollback = lines;
        self
    }

    pub fn with_env(mut self, key: impl Into<String>, value: impl Into<String>) -> Self {
        self.env.push((key.into(), value.into()));
        self
    }
}

/// Scroll operations understood by the terminal view.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ScrollDirection {
    Up(usize),
    Down(usize),
    PageUp,
    PageDown,
    Top,
    Bottom,
}

#[derive(Debug, Default)]
struct SessionMetadata {
    title: Option<String>,
    bells: u64,
    clipboard: Option<String>,
    cwd: Option<PathBuf>,
    cwd_reported: bool,
}

/// Listener for Alacritty events that affect session state or require a write
/// back to the PTY.
struct TerminalListener {
    metadata: Arc<Mutex<SessionMetadata>>,
    writer: SharedWriter,
}

impl EventListener for TerminalListener {
    fn send_event(&self, event: Event) {
        match event {
            Event::Title(title) => lock(&self.metadata).title = Some(title),
            Event::ResetTitle => lock(&self.metadata).title = None,
            Event::Bell => {
                let mut metadata = lock(&self.metadata);
                metadata.bells = metadata.bells.saturating_add(1);
            }
            Event::ClipboardStore(_, text) => lock(&self.metadata).clipboard = Some(text),
            Event::PtyWrite(text) => {
                let mut writer = lock(&self.writer);
                let _ = writer.write_all(text.as_bytes());
                let _ = writer.flush();
            }
            _ => {}
        }
    }
}

/// A PTY-backed terminal session.
///
/// The session owns the child process, the PTY master, and an Alacritty
/// `Term`. A reader thread feeds PTY output into the emulator and signals a
/// wakeup channel. UI code calls [`TerminalSession::snapshot`] and never holds
/// the terminal lock while drawing.
pub struct TerminalSession {
    id: u64,
    term: Arc<Mutex<Term<TerminalListener>>>,
    writer: SharedWriter,
    master: Mutex<Box<dyn MasterPty + Send>>,
    child: Mutex<Box<dyn Child + Send + Sync>>,
    size: Mutex<TerminalSize>,
    metadata: Arc<Mutex<SessionMetadata>>,
    wakeup: crossbeam_channel::Receiver<()>,
    exited: Arc<AtomicBool>,
    start_directory: PathBuf,
    pid: Option<u32>,
}

impl TerminalSession {
    /// Spawn a shell in a new pseudo-terminal.
    pub fn spawn(id: u64, options: TerminalOptions) -> Result<Self> {
        let size = options.size.clamped();
        let start_directory = resolve_directory(options.working_directory.as_deref());
        let pty_system = native_pty_system();
        let pair = pty_system
            .openpty(size.pty_size())
            .map_err(|error| TerminalError::Open(error.to_string()))?;

        let shell = options.shell.clone().unwrap_or_else(default_shell);
        let mut command = CommandBuilder::new(&shell);
        for argument in &options.args {
            command.arg(argument);
        }
        command.env("TERM", "xterm-256color");
        command.env("COLORTERM", "truecolor");
        command.env("TERM_PROGRAM", "TavryneCode");
        command.env("TERM_PROGRAM_VERSION", env!("CARGO_PKG_VERSION"));
        if !start_directory.as_os_str().is_empty() {
            command.cwd(&start_directory);
        }
        for (key, value) in &options.env {
            command.env(key, value);
        }

        let child = pair
            .slave
            .spawn_command(command)
            .map_err(|error| TerminalError::Spawn {
                shell: shell.display().to_string(),
                message: error.to_string(),
            })?;
        let pid = child.process_id();
        drop(pair.slave);

        let reader = pair
            .master
            .try_clone_reader()
            .map_err(|error| TerminalError::Open(error.to_string()))?;
        let writer: Box<dyn Write + Send> = pair
            .master
            .take_writer()
            .map_err(|error| TerminalError::Open(error.to_string()))?;
        let writer = Arc::new(Mutex::new(writer));

        let metadata = Arc::new(Mutex::new(SessionMetadata {
            cwd: (!start_directory.as_os_str().is_empty()).then(|| start_directory.clone()),
            ..SessionMetadata::default()
        }));
        let listener = TerminalListener {
            metadata: Arc::clone(&metadata),
            writer: Arc::clone(&writer),
        };
        let config = Config {
            scrolling_history: options.scrollback.max(100),
            ..Config::default()
        };
        let term = Arc::new(Mutex::new(Term::new(config, &size, listener)));

        let (wake_sender, wakeup) = crossbeam_channel::bounded(1);
        let exited = Arc::new(AtomicBool::new(false));
        spawn_reader(
            id,
            reader,
            Arc::clone(&term),
            Arc::clone(&metadata),
            wake_sender,
            Arc::clone(&exited),
        )?;

        Ok(Self {
            id,
            term,
            writer,
            master: Mutex::new(pair.master),
            child: Mutex::new(child),
            size: Mutex::new(size),
            metadata,
            wakeup,
            exited,
            start_directory,
            pid,
        })
    }

    pub fn id(&self) -> u64 {
        self.id
    }

    pub fn size(&self) -> TerminalSize {
        *lock(&self.size)
    }

    pub fn title(&self) -> String {
        lock(&self.metadata)
            .title
            .clone()
            .unwrap_or_else(|| "Terminal".to_string())
    }

    pub fn bells(&self) -> u64 {
        lock(&self.metadata).bells
    }

    /// The directory the shell last reported, falling back to the directory the
    /// session was started in.
    pub fn cwd(&self) -> Option<PathBuf> {
        let (reported, cwd) = {
            let metadata = lock(&self.metadata);
            (metadata.cwd_reported, metadata.cwd.clone())
        };
        if reported {
            return cwd;
        }
        // On Linux the kernel knows the shell's directory even when the shell
        // has no OSC 7 integration, which is the common case for bash.
        #[cfg(target_os = "linux")]
        if !self.exited.load(Ordering::SeqCst) {
            if let Some(pid) = self.pid {
                if let Ok(path) = std::fs::read_link(format!("/proc/{pid}/cwd")) {
                    if path.is_absolute() {
                        return Some(path);
                    }
                }
            }
        }
        cwd
    }

    /// The directory the session was spawned in.
    pub fn start_directory(&self) -> &std::path::Path {
        &self.start_directory
    }

    /// Take the most recent OSC 52 clipboard request, if any.
    pub fn take_clipboard(&self) -> Option<String> {
        lock(&self.metadata).clipboard.take()
    }

    pub fn modes(&self) -> TerminalModes {
        let term = lock(&self.term);
        let mode = term.mode();
        TerminalModes {
            application_cursor: mode.contains(TermMode::APP_CURSOR),
            bracketed_paste: mode.contains(TermMode::BRACKETED_PASTE),
            alternate_screen: mode.contains(TermMode::ALT_SCREEN),
        }
    }

    /// Write raw bytes to the PTY.
    pub fn write(&self, bytes: &[u8]) -> Result<()> {
        let mut writer = lock(&self.writer);
        writer.write_all(bytes)?;
        writer.flush()?;
        Ok(())
    }

    /// Encode and send a key press using the terminal's current modes.
    pub fn write_key(&self, key: TerminalKey, modifiers: KeyModifiers) -> Result<()> {
        if let Some(bytes) = encode_key(key, modifiers, self.modes()) {
            self.write(&bytes)?;
        }
        Ok(())
    }

    /// Paste text, using bracketed paste when the program requested it.
    pub fn paste(&self, text: &str) -> Result<()> {
        if self.modes().bracketed_paste {
            let mut payload = Vec::with_capacity(text.len() + 12);
            payload.extend_from_slice(b"\x1b[200~");
            payload.extend_from_slice(text.as_bytes());
            payload.extend_from_slice(b"\x1b[201~");
            self.write(&payload)
        } else {
            let normalized = text.replace("\r\n", "\r").replace('\n', "\r");
            self.write(normalized.as_bytes())
        }
    }

    pub fn resize(&self, size: TerminalSize) -> Result<()> {
        let size = size.clamped();
        lock(&self.master)
            .resize(size.pty_size())
            .map_err(|error| TerminalError::Resize(error.to_string()))?;
        lock(&self.term).resize(size);
        *lock(&self.size) = size;
        Ok(())
    }

    pub fn scroll(&self, direction: ScrollDirection) {
        let scroll = match direction {
            ScrollDirection::Up(lines) => Scroll::Delta(-(lines.min(i32::MAX as usize) as i32)),
            ScrollDirection::Down(lines) => Scroll::Delta(lines.min(i32::MAX as usize) as i32),
            ScrollDirection::PageUp => Scroll::PageUp,
            ScrollDirection::PageDown => Scroll::PageDown,
            ScrollDirection::Top => Scroll::Top,
            ScrollDirection::Bottom => Scroll::Bottom,
        };
        lock(&self.term).scroll_display(scroll);
    }

    pub fn snapshot(&self) -> TerminalSnapshot {
        let title = lock(&self.metadata)
            .title
            .clone()
            .unwrap_or_else(|| "Terminal".to_string());
        let cwd = self.cwd();
        let term = lock(&self.term);
        TerminalSnapshot::from_term(&term, title, cwd)
    }

    /// The visible screen text, without colours or per-cell strings.
    ///
    /// The header uses this for cheap checks such as whether recent output came
    /// from Python. It mirrors [`TerminalSnapshot::text`] but skips the work
    /// needed to render cells.
    pub fn screen_text(&self) -> String {
        let term = lock(&self.term);
        let content = term.renderable_content();
        let columns = term.columns().max(1);
        let rows = term.screen_lines().max(1);
        let display_offset = content.display_offset as i32;
        let mut lines = vec![String::with_capacity(columns); rows];
        for indexed in content.display_iter {
            let row = indexed.point.line.0 + display_offset;
            let column = indexed.point.column.0;
            if row < 0 || column >= columns {
                continue;
            }
            let row = row as usize;
            if row >= rows {
                continue;
            }
            let cell = indexed.cell;
            if cell
                .flags
                .intersects(Flags::WIDE_CHAR_SPACER | Flags::LEADING_WIDE_CHAR_SPACER)
            {
                continue;
            }
            let line = &mut lines[row];
            line.push(cell.c);
            if let Some(zerowidth) = cell.zerowidth() {
                line.extend(zerowidth);
            }
        }
        for line in &mut lines {
            let end = line.trim_end().len();
            line.truncate(end);
        }
        lines.join("\n")
    }

    /// Whether the child is still running.
    pub fn is_running(&self) -> bool {
        if self.exited.load(Ordering::SeqCst) {
            return false;
        }
        matches!(lock(&self.child).try_wait(), Ok(None))
    }

    pub fn exit_code(&self) -> Option<u32> {
        match lock(&self.child).try_wait() {
            Ok(Some(status)) => Some(status.exit_code()),
            _ => None,
        }
    }

    pub fn kill(&self) -> Result<()> {
        lock(&self.child).kill()?;
        Ok(())
    }

    /// Consume a pending render wakeup.
    pub fn take_wakeup(&self) -> bool {
        let mut woke = false;
        while self.wakeup.try_recv().is_ok() {
            woke = true;
        }
        woke
    }
}

impl Drop for TerminalSession {
    fn drop(&mut self) {
        if let Ok(mut child) = self.child.lock() {
            let _ = child.kill();
        }
    }
}

fn lock<T>(mutex: &Mutex<T>) -> MutexGuard<'_, T> {
    mutex
        .lock()
        .unwrap_or_else(|poisoned| poisoned.into_inner())
}

fn spawn_reader(
    id: u64,
    mut reader: Box<dyn Read + Send>,
    term: Arc<Mutex<Term<TerminalListener>>>,
    metadata: Arc<Mutex<SessionMetadata>>,
    wakeup: crossbeam_channel::Sender<()>,
    exited: Arc<AtomicBool>,
) -> Result<()> {
    thread::Builder::new()
        .name(format!("tavryne-terminal-{id}"))
        .spawn(move || {
            let mut processor: Processor<StdSyncHandler> = Processor::new();
            let mut scanner = CwdScanner::default();
            let mut buffer = [0u8; 8192];
            loop {
                match reader.read(&mut buffer) {
                    Ok(0) => break,
                    Ok(read) => {
                        if let Some(cwd) = scanner.feed(&buffer[..read]) {
                            let mut metadata = lock(&metadata);
                            metadata.cwd = Some(cwd);
                            metadata.cwd_reported = true;
                        }
                        {
                            let mut term = lock(&term);
                            processor.advance(&mut *term, &buffer[..read]);
                        }
                        let _ = wakeup.try_send(());
                    }
                    Err(error) if error.kind() == std::io::ErrorKind::Interrupted => continue,
                    Err(_) => break,
                }
            }
            exited.store(true, Ordering::SeqCst);
            let _ = wakeup.try_send(());
        })
        .map_err(|error| TerminalError::Spawn {
            shell: "terminal reader".to_string(),
            message: error.to_string(),
        })?;
    Ok(())
}

fn resolve_directory(directory: Option<&std::path::Path>) -> PathBuf {
    let current = std::env::current_dir().unwrap_or_default();
    match directory {
        Some(path) if path.is_absolute() => path.to_path_buf(),
        Some(path) => current.join(path),
        None => current,
    }
}

/// The user's preferred shell, or a sensible platform default.
pub fn default_shell() -> PathBuf {
    if let Some(shell) = std::env::var_os("SHELL") {
        let path = PathBuf::from(shell);
        if path.is_file() {
            return path;
        }
    }

    #[cfg(windows)]
    {
        if let Some(shell) = std::env::var_os("COMSPEC") {
            let path = PathBuf::from(shell);
            if path.is_file() {
                return path;
            }
        }
        return PathBuf::from("powershell.exe");
    }

    #[cfg(not(windows))]
    {
        for candidate in ["/bin/bash", "/bin/sh"] {
            let path = PathBuf::from(candidate);
            if path.is_file() {
                return path;
            }
        }
        PathBuf::from("sh")
    }
}

#[cfg(test)]
mod tests {
    use std::fs;
    use std::time::{Duration, Instant};

    use tempfile::TempDir;

    use super::*;

    #[cfg(unix)]
    fn wait_for_output(session: &TerminalSession, needle: &str) -> bool {
        let deadline = Instant::now() + Duration::from_secs(5);
        while Instant::now() < deadline {
            if session.snapshot().contains(needle) {
                return true;
            }
            std::thread::sleep(Duration::from_millis(20));
        }
        false
    }

    #[cfg(unix)]
    #[test]
    fn renders_output_from_a_shell() {
        let session = TerminalSession::spawn(
            1,
            TerminalOptions::default()
                .with_shell("/bin/sh")
                .with_args(["-c", "printf 'hello from pty\\n'"])
                .with_size(TerminalSize::new(40, 10)),
        )
        .unwrap();
        assert!(wait_for_output(&session, "hello from pty"));
        assert_eq!(session.size().columns, 40);
        assert_eq!(session.title(), "Terminal");
    }

    #[cfg(unix)]
    #[test]
    fn screen_text_matches_the_rendered_snapshot() {
        let session = TerminalSession::spawn(
            9,
            TerminalOptions::default()
                .with_shell("/bin/sh")
                .with_args(["-c", "printf 'alpha\\nbeta\\n'"])
                .with_size(TerminalSize::new(40, 10)),
        )
        .unwrap();
        assert!(wait_for_output(&session, "beta"));
        assert_eq!(
            session.screen_text().trim_end(),
            session.snapshot().text().trim_end()
        );
    }

    #[cfg(unix)]
    #[test]
    fn writes_input_to_the_shell() {
        let workspace = TempDir::new().unwrap();
        let session = TerminalSession::spawn(
            2,
            TerminalOptions::default()
                .with_shell("/bin/sh")
                .with_working_directory(workspace.path())
                .with_size(TerminalSize::new(60, 15)),
        )
        .unwrap();
        session.write(b"printf 'result-%s\\n' ok\r").unwrap();
        assert!(wait_for_output(&session, "result-ok"));
    }

    #[cfg(unix)]
    #[test]
    fn resize_updates_the_session_and_pty() {
        let session = TerminalSession::spawn(
            3,
            TerminalOptions::default()
                .with_shell("/bin/sh")
                .with_args(["-c", "sleep 5"])
                .with_size(TerminalSize::new(40, 10)),
        )
        .unwrap();
        session.resize(TerminalSize::new(100, 30)).unwrap();
        assert_eq!(session.size(), TerminalSize::new(100, 30));
    }

    #[cfg(unix)]
    #[test]
    fn key_input_respects_application_cursor_mode() {
        let session = TerminalSession::spawn(
            4,
            TerminalOptions::default()
                .with_shell("/bin/sh")
                .with_args(["-c", "cat >/dev/null"]),
        )
        .unwrap();
        // Plain arrows are CSI sequences before a program enables the mode.
        assert!(!session.modes().application_cursor);
        session
            .write_key(TerminalKey::Up, KeyModifiers::NONE)
            .unwrap();
    }

    #[cfg(unix)]
    #[test]
    fn killing_a_session_stops_it() {
        let session = TerminalSession::spawn(
            5,
            TerminalOptions::default()
                .with_shell("/bin/sh")
                .with_args(["-c", "sleep 30"]),
        )
        .unwrap();
        assert!(session.is_running());
        session.kill().unwrap();
        let deadline = Instant::now() + Duration::from_secs(5);
        while Instant::now() < deadline {
            if !session.is_running() {
                return;
            }
            std::thread::sleep(Duration::from_millis(20));
        }
        panic!("session did not exit after kill");
    }

    #[cfg(unix)]
    #[test]
    fn writes_files_in_the_requested_working_directory() {
        let workspace = TempDir::new().unwrap();
        let session = TerminalSession::spawn(
            6,
            TerminalOptions::default()
                .with_shell("/bin/sh")
                .with_working_directory(workspace.path())
                .with_size(TerminalSize::new(60, 15)),
        )
        .unwrap();
        session.write(b"printf 'made' > created.txt\r").unwrap();
        let deadline = Instant::now() + Duration::from_secs(5);
        while Instant::now() < deadline {
            if fs::read_to_string(workspace.path().join("created.txt")).is_ok() {
                return;
            }
            std::thread::sleep(Duration::from_millis(20));
        }
        panic!("shell did not create the file");
    }

    #[cfg(unix)]
    #[test]
    fn tracks_the_directory_reported_with_osc_7() {
        let workspace = TempDir::new().unwrap();
        let inner = workspace.path().join("inner");
        fs::create_dir(&inner).unwrap();
        let session = TerminalSession::spawn(
            7,
            TerminalOptions::default()
                .with_shell("/bin/sh")
                .with_working_directory(workspace.path())
                .with_size(TerminalSize::new(60, 15)),
        )
        .unwrap();
        assert_eq!(session.cwd().as_deref(), Some(workspace.path()));
        let uri = format!("file://{}", inner.display());
        session
            .write(format!("printf '\\033]7;{uri}\\007'\r").as_bytes())
            .unwrap();
        let deadline = Instant::now() + Duration::from_secs(5);
        while Instant::now() < deadline {
            if session.cwd().as_deref() == Some(inner.as_path()) {
                return;
            }
            std::thread::sleep(Duration::from_millis(20));
        }
        panic!("session did not track OSC 7: {:?}", session.cwd());
    }

    #[cfg(unix)]
    #[test]
    fn keeps_osc_8_hyperlinks_on_cells() {
        let session = TerminalSession::spawn(
            8,
            TerminalOptions::default()
                .with_shell("/bin/sh")
                .with_args([
                    "-c",
                    "printf '\\033]8;;https://example.com\\007link\\033]8;;\\007\\n'",
                ])
                .with_size(TerminalSize::new(60, 15)),
        )
        .unwrap();
        assert!(wait_for_output(&session, "link"));
        assert!(
            session
                .snapshot()
                .cells
                .iter()
                .any(|cell| cell.hyperlink.as_deref() == Some("https://example.com"))
        );
    }

    #[test]
    fn default_shell_is_not_empty() {
        assert!(!default_shell().as_os_str().is_empty());
    }
}
