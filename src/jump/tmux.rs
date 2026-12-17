//! tmux backend.
//!
//! Only applicable when abtop itself runs inside tmux (a `switch-client` needs
//! a tmux context). Maps the agent PID to the owning pane by process descent,
//! then switches client/window/pane. When the PID is in no tmux pane the
//! attempt is `NotApplicable`, letting another backend try.
//!
//! [`select_pane_for_pid`] is the context-free variant used by the
//! `--json-stream` stdin command: it works without `$TMUX` and never runs
//! `switch-client`, it only selects the window and pane that own the PID.

use super::{find_pane_target, is_descendant_of, JumpAttempt, TerminalJumper};
use std::process::Command;

pub struct TmuxJumper;

impl TerminalJumper for TmuxJumper {
    fn name(&self) -> &'static str {
        "tmux"
    }

    fn try_jump(&self, pid: u32) -> JumpAttempt {
        if std::env::var("TMUX").is_err() {
            return JumpAttempt::NotApplicable;
        }
        let target = match pane_target(&tmux_command, pid) {
            Ok(Some(target)) => target,
            // PID not in any tmux pane — let another adapter try.
            Ok(None) => return JumpAttempt::NotApplicable,
            Err(e) => return JumpAttempt::Failed(e),
        };
        if let Some(session_name) = target.split(':').next() {
            let _ = Command::new("tmux")
                .args(["switch-client", "-t", session_name])
                .status();
        }
        if let Some(window) = target.split('.').next() {
            let _ = Command::new("tmux")
                .args(["select-window", "-t", window])
                .status();
        }
        let _ = Command::new("tmux")
            .args(["select-pane", "-t", &target])
            .status();
        JumpAttempt::Jumped
    }
}

/// Select the tmux window and pane that contain `pid`, without needing
/// `$TMUX` and without touching any client (no `switch-client`).
pub fn select_pane_for_pid(pid: u32) -> JumpAttempt {
    select_pane_with(&tmux_command, pid)
}

fn tmux_command() -> Command {
    Command::new("tmux")
}

/// `select_pane_for_pid` with an injectable `tmux` command builder, so tests
/// can point every call at an isolated tmux server.
fn select_pane_with(tmux: &dyn Fn() -> Command, pid: u32) -> JumpAttempt {
    let target = match pane_target(tmux, pid) {
        Ok(Some(target)) => target,
        Ok(None) => return JumpAttempt::NotApplicable,
        Err(e) => return JumpAttempt::Failed(e),
    };
    // `target` is `session:window.pane`; the window part is `session:window`.
    let window = target.split('.').next().unwrap_or(&target);
    let _ = tmux().args(["select-window", "-t", window]).status();
    match tmux().args(["select-pane", "-t", &target]).status() {
        Ok(s) if s.success() => JumpAttempt::Jumped,
        Ok(s) => JumpAttempt::Failed(format!("select-pane exited with {s}")),
        Err(e) => JumpAttempt::Failed(format!("tmux not runnable ({e})")),
    }
}

/// Resolve the `session:window.pane` target whose pane owns `pid`.
/// `Ok(None)` means no pane contains it (or no tmux server is running).
fn pane_target(tmux: &dyn Fn() -> Command, pid: u32) -> Result<Option<String>, String> {
    let out = tmux()
        .args([
            "list-panes",
            "-a",
            "-F",
            "#{pane_pid} #{session_name}:#{window_index}.#{pane_index}",
        ])
        .output()
        .map_err(|e| format!("tmux not runnable ({e})"))?;
    let stdout = String::from_utf8_lossy(&out.stdout);
    Ok(find_pane_target(&stdout, |pane_pid| {
        is_descendant_of(pid, pane_pid)
    }))
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::path::PathBuf;

    /// Owns an isolated tmux server (private `TMUX_TMPDIR`, no `$TMUX`) and
    /// kills only that server on drop. Every tmux call in the test goes
    /// through [`Isolated::cmd`], never the default socket.
    struct Isolated {
        dir: PathBuf,
    }

    impl Isolated {
        fn cmd(&self) -> Command {
            let mut c = Command::new("tmux");
            c.env("TMUX_TMPDIR", &self.dir).env_remove("TMUX");
            c
        }

        fn out(&self, args: &[&str]) -> String {
            let o = self.cmd().args(args).output().unwrap();
            String::from_utf8_lossy(&o.stdout).trim().to_string()
        }
    }

    impl Drop for Isolated {
        fn drop(&mut self) {
            let _ = self.cmd().arg("kill-server").status();
            let _ = std::fs::remove_dir_all(&self.dir);
        }
    }

    #[test]
    fn select_pane_for_pid_works_without_tmux_env_on_an_isolated_server() {
        if Command::new("tmux").arg("-V").output().is_err() {
            return; // tmux not installed: skip
        }
        let dir = std::env::temp_dir().join(format!("abtop-tmux-test-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let tmux = Isolated { dir };

        let started = tmux
            .cmd()
            .args(["-f", "/dev/null", "new-session", "-d", "-s", "t"])
            .args(["-x", "80", "-y", "24", "sleep 60"])
            .status()
            .unwrap();
        assert!(started.success());
        assert!(tmux
            .cmd()
            .args(["new-window", "-t", "t", "sleep 60"])
            .status()
            .unwrap()
            .success());
        // The second window is now active; pane of window 0 must be selected.
        assert_eq!(
            tmux.out(&["display-message", "-p", "-t", "t", "#{window_index}"]),
            "1"
        );
        let pane_pid: u32 = tmux
            .out(&["list-panes", "-t", "t:0", "-F", "#{pane_pid}"])
            .parse()
            .unwrap();

        let attempt = select_pane_with(&|| tmux.cmd(), pane_pid);
        assert_eq!(attempt, JumpAttempt::Jumped);
        assert_eq!(
            tmux.out(&["display-message", "-p", "-t", "t", "#{window_index}"]),
            "0"
        );

        // A PID outside every pane is not acted on.
        let outside = select_pane_with(&|| tmux.cmd(), std::process::id());
        assert_eq!(outside, JumpAttempt::NotApplicable);
    }
}
