//! Linux controlling terminal for an interactive command, not an agent pipe.
use std::fs::{File, OpenOptions};
use std::io::{self, Read};
use std::os::fd::{AsRawFd, FromRawFd};
use std::os::unix::fs::OpenOptionsExt;
use std::os::unix::process::CommandExt;
use std::process::Command;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Arc;

pub(super) fn attach(cmd: &mut Command, exited: Arc<AtomicBool>) -> io::Result<(File, Reader)> {
    // Open both ends close-on-exec so concurrently spawned jobs can't inherit
    // this terminal. Only the master is nonblocking (it serves the UI thread).
    let master = OpenOptions::new()
        .read(true)
        .write(true)
        .custom_flags(libc::O_NOCTTY | libc::O_NONBLOCK)
        .open("/dev/ptmx")?;
    let fd = master.as_raw_fd();
    // SAFETY: fd is a live PTY master. TIOCGPTPEER returns a new, owned fd.
    let slave = unsafe {
        if libc::grantpt(fd) < 0 || libc::unlockpt(fd) < 0 {
            return Err(io::Error::last_os_error());
        }
        let flags = libc::O_RDWR | libc::O_NOCTTY | libc::O_CLOEXEC;
        let peer = libc::ioctl(fd, libc::TIOCGPTPEER, flags);
        if peer < 0 {
            return Err(io::Error::last_os_error());
        }
        File::from_raw_fd(peer)
    };
    let size = libc::winsize {
        ws_row: 24,
        ws_col: crate::term::TTY_COLS,
        ws_xpixel: 0,
        ws_ypixel: 0,
    };
    if unsafe { libc::ioctl(fd, libc::TIOCSWINSZ, &size) } < 0 {
        return Err(io::Error::last_os_error());
    }
    cmd.stdin(slave.try_clone()?)
        .stdout(slave.try_clone()?)
        .stderr(slave);
    // SAFETY: the child only issues session/tty syscalls after fork. Stdio
    // is installed before pre_exec. /dev/tty now refers to this tab, not the
    // terminal that launched Tavryne Code, even for programs that redirect stdin.
    unsafe {
        cmd.pre_exec(|| {
            if libc::setsid() < 0 || libc::ioctl(libc::STDIN_FILENO, libc::TIOCSCTTY, 0) < 0 {
                return Err(io::Error::last_os_error());
            }
            Ok(())
        });
    }
    let reader = Reader {
        master: master.try_clone()?,
        exited,
    };
    Ok((master, reader))
}

pub(super) struct Reader {
    master: File,
    exited: Arc<AtomicBool>,
}

impl Read for Reader {
    fn read(&mut self, buf: &mut [u8]) -> io::Result<usize> {
        loop {
            let exited = self.exited.load(Ordering::Acquire);
            match self.master.read(buf) {
                Err(err) if err.kind() == io::ErrorKind::Interrupted => continue,
                Err(err) if err.kind() == io::ErrorKind::WouldBlock => {}
                result => return result,
            }
            // Drain pending output but don't block Exit indefinitely if a
            // background descendant inherited the slave after the shell exited.
            if exited {
                return Ok(0);
            }
            let mut pollfd = libc::pollfd {
                fd: self.master.as_raw_fd(),
                events: libc::POLLIN,
                revents: 0,
            };
            if unsafe { libc::poll(&mut pollfd, 1, 250) } < 0 {
                let err = io::Error::last_os_error();
                if err.kind() != io::ErrorKind::Interrupted {
                    return Err(err);
                }
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::super::{shell_command_for, ProcEvent, Procs, ShellProfile};
    use futures::channel::mpsc::{TryRecvError, UnboundedReceiver};
    use std::time::{Duration, Instant};

    fn next(rx: &mut UnboundedReceiver<ProcEvent>) -> ProcEvent {
        let deadline = Instant::now() + Duration::from_secs(5);
        loop {
            match rx.try_recv() {
                Ok(event) => return event,
                Err(TryRecvError::Empty) if Instant::now() < deadline => {
                    std::thread::sleep(Duration::from_millis(5));
                }
                Err(err) => panic!("no process event: {err}"),
            }
        }
    }

    #[test]
    fn controlling_tty_prompts_without_echo_then_restores_normal_input() {
        // No sudo, privileges or real secrets. Like sudo, interact through
        // /dev/tty even though the command's own stdin is redirected.
        let script = r#"
            set -e
            test -t 0 && test -t 1 && test -t 2 || exit 1
            exec </dev/null
            stty -echo </dev/tty
            printf 'PIN: ' >/dev/tty
            IFS= read -r answer </dev/tty
            test "$answer" = ' fixture-42! '
            stty echo </dev/tty
            printf '\nProceed? ' >&2
            IFS= read -r reply </dev/tty
            test "$reply" = yes
            printf 'finished\n'
        "#;
        let cmd = shell_command_for(ShellProfile::Sh, script, &Default::default());
        let (mut procs, mut rx) = Procs::new();
        let id = procs.spawn_terminal(cmd, None).unwrap();
        let mut output = String::new();
        loop {
            match next(&mut rx) {
                ProcEvent::Output { text, .. } => {
                    output.push_str(&text);
                    if output.ends_with("PIN: ") {
                        // A typo, Backspace, the correction and Enter.
                        assert!(procs.write_stdin(id, " fixture-43\x7f2! \r"));
                    } else if output.ends_with("Proceed? ") {
                        assert!(procs.write_stdin(id, "yes\r"));
                    }
                }
                ProcEvent::Exit { code, .. } => {
                    assert_eq!(code, Some(0));
                    break;
                }
            }
        }
        assert_eq!(output.replace('\r', ""), "PIN: \nProceed? yes\nfinished\n");
        assert!(!procs.write_stdin(id, "late"));
        procs.forget(id);
    }

    #[test]
    fn control_c_interrupts_a_prompt_and_tab_close_stops_the_session() {
        for hard_stop in [false, true] {
            let cmd = shell_command_for(
                ShellProfile::Sh,
                "trap 'exit 130' INT; stty -echo; printf ready; read -r answer",
                &Default::default(),
            );
            let (mut procs, mut rx) = Procs::new();
            let id = procs.spawn_terminal(cmd, None).unwrap();
            assert!(matches!(next(&mut rx), ProcEvent::Output { .. }));
            if hard_stop {
                procs.kill(id);
            } else {
                assert!(procs.write_stdin(id, "\x03"));
            }
            let ProcEvent::Exit { code, .. } = next(&mut rx) else {
                panic!("unexpected echo");
            };
            assert_eq!(code, if hard_stop { None } else { Some(130) });
            assert!(!procs.is_alive(id));
            procs.forget(id);
        }
    }

    #[test]
    fn agent_and_output_processes_still_have_separate_pipes() {
        for agent in [false, true] {
            let cmd = shell_command_for(
                ShellProfile::Sh,
                "if test -t 0 || test -t 1 || test -t 2; then exit 1; fi; echo diagnostic >&2",
                &Default::default(),
            );
            let (mut procs, mut rx) = Procs::new();
            let id = if agent {
                procs.spawn_isolated(cmd, None, "test").unwrap()
            } else {
                procs.spawn(cmd, None).unwrap()
            };
            assert!(matches!(next(&mut rx), ProcEvent::Output { err: true, .. }));
            assert!(matches!(
                next(&mut rx),
                ProcEvent::Exit { code: Some(0), .. }
            ));
            procs.forget(id);
        }
    }
}
