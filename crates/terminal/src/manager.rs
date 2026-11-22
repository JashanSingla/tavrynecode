use crate::error::Result;
use crate::session::{TerminalOptions, TerminalSession};

/// Owns terminal sessions and the active tab index.
///
/// The manager is created immediately but spawns nothing until
/// [`TerminalManager::new_session`] is called, so opening the application does
/// not pay for a shell process.
pub struct TerminalManager {
    sessions: Vec<TerminalSession>,
    active: usize,
    next_id: u64,
    options: TerminalOptions,
}

impl TerminalManager {
    pub fn new(options: TerminalOptions) -> Self {
        Self {
            sessions: Vec::new(),
            active: 0,
            next_id: 1,
            options,
        }
    }

    pub fn with_defaults() -> Self {
        Self::new(TerminalOptions::default())
    }

    pub fn options(&self) -> &TerminalOptions {
        &self.options
    }

    pub fn set_options(&mut self, options: TerminalOptions) {
        self.options = options;
    }

    pub fn len(&self) -> usize {
        self.sessions.len()
    }

    pub fn is_empty(&self) -> bool {
        self.sessions.is_empty()
    }

    pub fn sessions(&self) -> &[TerminalSession] {
        &self.sessions
    }

    pub fn session(&self, id: u64) -> Option<&TerminalSession> {
        self.sessions.iter().find(|session| session.id() == id)
    }

    pub fn session_mut(&mut self, id: u64) -> Option<&mut TerminalSession> {
        self.sessions.iter_mut().find(|session| session.id() == id)
    }

    pub fn active(&self) -> Option<&TerminalSession> {
        self.sessions.get(self.active)
    }

    pub fn active_mut(&mut self) -> Option<&mut TerminalSession> {
        self.sessions.get_mut(self.active)
    }

    pub fn active_id(&self) -> Option<u64> {
        self.active().map(TerminalSession::id)
    }

    pub fn active_index(&self) -> Option<usize> {
        if self.sessions.is_empty() {
            None
        } else {
            Some(self.active)
        }
    }

    /// Spawn a session with the manager's default options.
    pub fn new_session(&mut self) -> Result<u64> {
        let options = self.options.clone();
        self.new_session_with(options)
    }

    /// Spawn a session and make it active.
    pub fn new_session_with(&mut self, options: TerminalOptions) -> Result<u64> {
        let id = self.next_id;
        let session = TerminalSession::spawn(id, options)?;
        self.next_id += 1;
        self.sessions.push(session);
        self.active = self.sessions.len() - 1;
        Ok(id)
    }

    /// Replace the active session with a fresh shell, keeping its tab position.
    pub fn restart_active_with(&mut self, options: TerminalOptions) -> Result<u64> {
        if self.sessions.is_empty() {
            return self.new_session_with(options);
        }
        let id = self.next_id;
        let session = TerminalSession::spawn(id, options)?;
        self.next_id += 1;
        let previous = std::mem::replace(&mut self.sessions[self.active], session);
        drop(previous);
        Ok(id)
    }

    pub fn set_active(&mut self, id: u64) -> bool {
        if let Some(index) = self.sessions.iter().position(|session| session.id() == id) {
            self.active = index;
            true
        } else {
            false
        }
    }

    pub fn set_active_index(&mut self, index: usize) -> bool {
        if index < self.sessions.len() {
            self.active = index;
            true
        } else {
            false
        }
    }

    /// Select the next session, wrapping around.
    pub fn next_session(&mut self) -> Option<u64> {
        if self.sessions.is_empty() {
            return None;
        }
        self.active = (self.active + 1) % self.sessions.len();
        self.active_id()
    }

    /// Select the previous session, wrapping around.
    pub fn previous_session(&mut self) -> Option<u64> {
        if self.sessions.is_empty() {
            return None;
        }
        self.active = (self.active + self.sessions.len() - 1) % self.sessions.len();
        self.active_id()
    }

    /// Close a session by id, returning its id when it existed.
    pub fn close(&mut self, id: u64) -> Option<u64> {
        let index = self
            .sessions
            .iter()
            .position(|session| session.id() == id)?;
        self.sessions.remove(index);
        if self.sessions.is_empty() {
            self.active = 0;
        } else if index < self.active {
            self.active -= 1;
        } else if self.active >= self.sessions.len() {
            self.active = self.sessions.len() - 1;
        }
        Some(id)
    }

    pub fn close_active(&mut self) -> Option<u64> {
        let id = self.active_id()?;
        self.close(id)
    }

    pub fn close_all(&mut self) {
        self.sessions.clear();
        self.active = 0;
    }

    /// Whether any session changed since the last poll.
    pub fn take_wakeup(&self) -> bool {
        self.sessions.iter().any(|session| session.take_wakeup())
    }

    /// Remove sessions whose child process has exited.
    ///
    /// Callers that want to keep a dead terminal visible (for its final output)
    /// should not call this automatically.
    pub fn remove_exited(&mut self) -> Vec<u64> {
        let mut removed = Vec::new();
        let mut index = 0;
        while index < self.sessions.len() {
            if self.sessions[index].is_running() {
                index += 1;
            } else {
                removed.push(self.sessions.remove(index).id());
                if self.sessions.is_empty() {
                    self.active = 0;
                } else if index < self.active {
                    self.active -= 1;
                } else if self.active >= self.sessions.len() {
                    self.active = self.sessions.len() - 1;
                }
            }
        }
        removed
    }
}

impl Default for TerminalManager {
    fn default() -> Self {
        Self::with_defaults()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[cfg(unix)]
    fn sleeper() -> TerminalOptions {
        TerminalOptions::default()
            .with_shell("/bin/sh")
            .with_args(["-c", "sleep 30"])
    }

    #[test]
    fn starts_empty_without_spawning_a_shell() {
        let manager = TerminalManager::with_defaults();
        assert!(manager.is_empty());
        assert!(manager.active().is_none());
    }

    #[cfg(unix)]
    #[test]
    fn creates_and_cycles_sessions() {
        let mut manager = TerminalManager::with_defaults();
        let first = manager.new_session_with(sleeper()).unwrap();
        let second = manager.new_session_with(sleeper()).unwrap();
        assert_eq!(manager.len(), 2);
        assert_eq!(manager.active_id(), Some(second));
        assert_eq!(manager.active_index(), Some(1));

        assert_eq!(manager.next_session(), Some(first));
        assert_eq!(manager.previous_session(), Some(second));
        assert!(manager.set_active(first));
        assert_eq!(manager.active_id(), Some(first));
        assert!(!manager.set_active(999));
    }

    #[cfg(unix)]
    #[test]
    fn closing_sessions_keeps_the_active_index_valid() {
        let mut manager = TerminalManager::with_defaults();
        let first = manager.new_session_with(sleeper()).unwrap();
        let second = manager.new_session_with(sleeper()).unwrap();
        let third = manager.new_session_with(sleeper()).unwrap();
        assert_eq!(manager.active_id(), Some(third));

        assert_eq!(manager.close(third), Some(third));
        assert_eq!(manager.active_id(), Some(second));
        assert_eq!(manager.close(first), Some(first));
        assert_eq!(manager.active_id(), Some(second));
        assert_eq!(manager.close(second), Some(second));
        assert!(manager.is_empty());
        assert!(manager.active().is_none());
        assert_eq!(manager.close(1234), None);
    }

    #[cfg(unix)]
    #[test]
    fn close_all_terminates_every_session() {
        let mut manager = TerminalManager::with_defaults();
        manager.new_session_with(sleeper()).unwrap();
        manager.new_session_with(sleeper()).unwrap();
        manager.close_all();
        assert!(manager.is_empty());
        assert_eq!(manager.active_index(), None);
    }

    #[cfg(unix)]
    #[test]
    fn exited_sessions_can_be_removed() {
        let mut manager = TerminalManager::with_defaults();
        manager
            .new_session_with(
                TerminalOptions::default()
                    .with_shell("/bin/sh")
                    .with_args(["-c", "exit 0"]),
            )
            .unwrap();
        manager.new_session_with(sleeper()).unwrap();
        let deadline = std::time::Instant::now() + std::time::Duration::from_secs(5);
        while std::time::Instant::now() < deadline {
            if manager.sessions()[0].is_running() {
                std::thread::sleep(std::time::Duration::from_millis(20));
            } else {
                break;
            }
        }
        let removed = manager.remove_exited();
        assert_eq!(removed.len(), 1);
        assert_eq!(manager.len(), 1);
    }
}
