//! Keeps one `agents-dashboard --json-stream` child running (normally over
//! SSH), parses its snapshot lines and reconnects with a growing delay when
//! the stream ends.

use crate::model::{self, Snapshot};
use std::io::{BufRead, BufReader, Write};
use std::process::{Child, ChildStdin, Command, ExitStatus, Stdio};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex, MutexGuard, PoisonError};
use std::thread;
use std::time::{Duration, Instant};

/// Delay before each reconnect attempt; the last value repeats.
const BACKOFF: [Duration; 5] = [
    Duration::from_secs(2),
    Duration::from_secs(4),
    Duration::from_secs(8),
    Duration::from_secs(16),
    Duration::from_secs(30),
];
const POLL: Duration = Duration::from_millis(100);
/// How long a child may linger after its stdout closed before it is killed.
const REAP_TIMEOUT: Duration = Duration::from_secs(2);
const MAX_REASON_CHARS: usize = 300;

#[derive(Debug, Clone, PartialEq)]
pub enum ConnState {
    Connecting,
    Connected,
    /// The stream ended or could not start; `retry_in` is the time left
    /// before the next attempt.
    Retrying {
        reason: String,
        retry_in: Duration,
    },
}

#[derive(Debug)]
pub struct Shared {
    pub state: ConnState,
    pub snapshot: Option<Arc<Snapshot>>,
    /// Number of snapshots received so far.
    pub counter: u64,
    /// Number of non-empty stdout lines that were not valid snapshots.
    pub unparseable: u64,
}

pub fn lock<T>(m: &Mutex<T>) -> MutexGuard<'_, T> {
    m.lock().unwrap_or_else(PoisonError::into_inner)
}

type ChildSlot = Arc<Mutex<Option<Child>>>;
/// Stdin of the running child; empty between connections.
type StdinSlot = Arc<Mutex<Option<ChildStdin>>>;
type Notify = Arc<dyn Fn() + Send + Sync>;
type Observer = Box<dyn FnMut(Event<'_>) + Send>;

/// What the observer is told, on the worker thread, right after the shared
/// state changed.
pub enum Event<'a> {
    Snapshot(&'a Snapshot),
    /// The stream ended; the next snapshot belongs to a new connection.
    Disconnected,
}

pub struct Handle {
    shared: Arc<Mutex<Shared>>,
    stop: Arc<AtomicBool>,
    child: ChildSlot,
    stdin: StdinSlot,
}

impl Handle {
    pub fn shared(&self) -> Arc<Mutex<Shared>> {
        Arc::clone(&self.shared)
    }

    /// Stop reconnecting and kill the running child. Safe to call twice.
    pub fn stop(&self) {
        self.stop.store(true, Ordering::SeqCst);
        if let Some(child) = lock(&self.child).as_mut() {
            let _ = child.kill();
        }
    }

    /// Write one line to the running child's stdin. Returns false when there
    /// is no live child or the write failed.
    pub fn send_line(&self, line: &str) -> bool {
        let mut slot = lock(&self.stdin);
        let Some(stdin) = slot.as_mut() else {
            return false;
        };
        stdin
            .write_all(format!("{line}\n").as_bytes())
            .and_then(|()| stdin.flush())
            .is_ok()
    }
}

impl Drop for Handle {
    fn drop(&mut self) {
        self.stop();
    }
}

/// Start the background thread that runs `argv` and keeps it running.
/// `on_update` wakes the UI; `observer` sees every snapshot and disconnect
/// even while the window is hidden.
pub fn start(
    argv: Vec<String>,
    on_update: impl Fn() + Send + Sync + 'static,
    observer: impl FnMut(Event<'_>) + Send + 'static,
) -> Handle {
    let shared = Arc::new(Mutex::new(Shared {
        state: ConnState::Connecting,
        snapshot: None,
        counter: 0,
        unparseable: 0,
    }));
    let handle = Handle {
        shared: Arc::clone(&shared),
        stop: Arc::new(AtomicBool::new(false)),
        child: Arc::new(Mutex::new(None)),
        stdin: Arc::new(Mutex::new(None)),
    };
    let worker = Worker {
        argv,
        shared,
        stop: Arc::clone(&handle.stop),
        child: Arc::clone(&handle.child),
        stdin: Arc::clone(&handle.stdin),
        notify: Arc::new(on_update),
        observer: Mutex::new(Box::new(observer)),
    };
    thread::spawn(move || worker.run());
    handle
}

struct Worker {
    argv: Vec<String>,
    shared: Arc<Mutex<Shared>>,
    stop: Arc<AtomicBool>,
    child: ChildSlot,
    stdin: StdinSlot,
    notify: Notify,
    observer: Mutex<Observer>,
}

impl Worker {
    fn run(self) {
        let mut attempt = 0usize;
        while !self.stopped() {
            self.set_state(ConnState::Connecting);
            let (got_snapshot, reason) = self.run_once();
            self.observe(Event::Disconnected);
            if self.stopped() {
                break;
            }
            if got_snapshot {
                attempt = 0;
            }
            let delay = BACKOFF[attempt.min(BACKOFF.len() - 1)];
            attempt += 1;
            self.set_state(ConnState::Retrying {
                reason: reason.clone(),
                retry_in: delay,
            });
            self.sleep(delay, &reason);
        }
    }

    fn observe(&self, event: Event<'_>) {
        let mut observer = lock(&self.observer);
        (*observer)(event);
    }

    fn stopped(&self) -> bool {
        self.stop.load(Ordering::SeqCst)
    }

    fn set_state(&self, state: ConnState) {
        lock(&self.shared).state = state;
        (self.notify)();
    }

    /// Wait out the backoff, keeping the remaining time in the state.
    fn sleep(&self, delay: Duration, reason: &str) {
        let end = Instant::now() + delay;
        while !self.stopped() {
            let left = end.saturating_duration_since(Instant::now());
            if left.is_zero() {
                break;
            }
            thread::sleep(POLL.min(left));
            lock(&self.shared).state = ConnState::Retrying {
                reason: reason.to_string(),
                retry_in: end.saturating_duration_since(Instant::now()),
            };
        }
    }

    fn spawn(&self) -> std::io::Result<Child> {
        let mut cmd = Command::new(&self.argv[0]);
        cmd.args(&self.argv[1..])
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .stderr(Stdio::piped());
        #[cfg(windows)]
        {
            use std::os::windows::process::CommandExt;
            cmd.creation_flags(0x0800_0000); // CREATE_NO_WINDOW
        }
        cmd.spawn()
    }

    /// Run one child to the end of its output. Returns whether it produced a
    /// snapshot and why it ended.
    fn run_once(&self) -> (bool, String) {
        let mut child = match self.spawn() {
            Ok(child) => child,
            Err(e) => return (false, format!("cannot start {}: {e}", self.argv[0])),
        };
        *lock(&self.stdin) = child.stdin.take();
        let stdout = child.stdout.take();
        let stderr = child.stderr.take();
        *lock(&self.child) = Some(child);
        // `stop()` may have run before the child was stored.
        if self.stopped() {
            self.kill_child();
        }

        let last_err = Arc::new(Mutex::new(String::new()));
        let err_thread = stderr.map(|pipe| {
            let last_err = Arc::clone(&last_err);
            thread::spawn(move || {
                for line in BufReader::new(pipe).split(b'\n').map_while(Result::ok) {
                    let line = String::from_utf8_lossy(&line);
                    let line = line.trim();
                    if !line.is_empty() {
                        *lock(&last_err) = line.chars().take(MAX_REASON_CHARS).collect();
                    }
                }
            })
        });

        let got_snapshot = stdout.is_some_and(|out| self.read_snapshots(out));
        // Closing stdin also lets a child that waits for input finish.
        *lock(&self.stdin) = None;
        let status = self.reap();
        if let Some(t) = err_thread {
            let _ = t.join();
        }
        let err = lock(&last_err).clone();
        let reason = if err.is_empty() {
            match status {
                Some(s) => format!("exited with {s}"),
                None => "connection closed".to_string(),
            }
        } else {
            err
        };
        (got_snapshot, reason)
    }

    fn read_snapshots(&self, out: impl std::io::Read) -> bool {
        let mut reader = BufReader::new(out);
        let mut buf = Vec::new();
        let mut got_snapshot = false;
        while !self.stopped() {
            buf.clear();
            match reader.read_until(b'\n', &mut buf) {
                Ok(0) | Err(_) => break,
                Ok(_) => {}
            }
            let line = String::from_utf8_lossy(&buf);
            let line = line.trim();
            if line.is_empty() {
                continue;
            }
            match model::parse_line(line) {
                Ok(snapshot) => {
                    got_snapshot = true;
                    let snapshot = Arc::new(snapshot);
                    {
                        let mut shared = lock(&self.shared);
                        shared.state = ConnState::Connected;
                        shared.snapshot = Some(Arc::clone(&snapshot));
                        shared.counter += 1;
                    }
                    self.observe(Event::Snapshot(&snapshot));
                    (self.notify)();
                }
                Err(_) => lock(&self.shared).unparseable += 1,
            }
        }
        got_snapshot
    }

    fn kill_child(&self) {
        if let Some(child) = lock(&self.child).as_mut() {
            let _ = child.kill();
        }
    }

    /// Collect the exit status of the finished child, killing it if it
    /// lingers after closing its output.
    fn reap(&self) -> Option<ExitStatus> {
        let deadline = Instant::now() + REAP_TIMEOUT;
        let mut killed = false;
        loop {
            let mut slot = lock(&self.child);
            let child = slot.as_mut()?;
            match child.try_wait() {
                Ok(Some(status)) => {
                    *slot = None;
                    return Some(status);
                }
                Ok(None) => {}
                Err(_) => {
                    *slot = None;
                    return None;
                }
            }
            if !killed && (self.stopped() || Instant::now() >= deadline) {
                let _ = child.kill();
                killed = true;
            }
            drop(slot);
            thread::sleep(Duration::from_millis(20));
        }
    }
}

#[cfg(all(test, unix))]
mod tests {
    use super::*;

    fn sh(script: &str) -> Vec<String> {
        vec!["sh".into(), "-c".into(), script.into()]
    }

    /// Poll `done` against the shared state until it is true or 5 s pass.
    fn wait_for(handle: &Handle, done: impl Fn(&Shared) -> bool) -> bool {
        let shared = handle.shared();
        let end = Instant::now() + Duration::from_secs(5);
        while Instant::now() < end {
            if done(&lock(&shared)) {
                return true;
            }
            thread::sleep(Duration::from_millis(10));
        }
        false
    }

    fn is_retrying(shared: &Shared) -> bool {
        matches!(shared.state, ConnState::Retrying { .. })
    }

    #[test]
    fn counts_snapshots_and_garbage_then_retries_after_exit() {
        let script = concat!(
            r#"echo '{"sessions":[{"pid":1,"status":"Waiting"}]}'; "#,
            "echo 'not json'; ",
            r#"echo '{"sessions":[{"pid":2,"status":"Done"}]}'; "#,
            "exit 3",
        );
        let handle = start(sh(script), || {}, |_| {});
        assert!(wait_for(&handle, is_retrying));
        let shared = handle.shared();
        let shared = lock(&shared);
        assert_eq!(shared.counter, 2);
        assert_eq!(shared.unparseable, 1);
        assert_eq!(shared.snapshot.as_ref().unwrap().sessions[0].pid, 2);
        match &shared.state {
            ConnState::Retrying { reason, retry_in } => {
                assert!(reason.contains('3'), "reason: {reason}");
                assert!(*retry_in <= BACKOFF[0]);
            }
            other => panic!("unexpected state {other:?}"),
        }
    }

    #[test]
    fn stderr_text_is_the_retry_reason() {
        let handle = start(
            sh("echo 'Permission denied (publickey).' >&2; exit 255"),
            || {},
            |_| {},
        );
        assert!(wait_for(&handle, is_retrying));
        let shared = handle.shared();
        let state = lock(&shared).state.clone();
        match &state {
            ConnState::Retrying { reason, .. } => {
                assert_eq!(reason, "Permission denied (publickey).");
            }
            other => panic!("unexpected state {other:?}"),
        }
    }

    #[test]
    fn missing_program_is_reported() {
        let handle = start(vec!["agents-monitor-no-such-program".into()], || {}, |_| {});
        assert!(wait_for(&handle, is_retrying));
        let shared = handle.shared();
        let state = lock(&shared).state.clone();
        match &state {
            ConnState::Retrying { reason, .. } => assert!(reason.contains("cannot start")),
            other => panic!("unexpected state {other:?}"),
        }
    }

    /// A unique, not yet existing path for a test to append stdin lines to.
    fn scratch_file(name: &str) -> std::path::PathBuf {
        let path =
            std::env::temp_dir().join(format!("agents-monitor-test-{}-{name}", std::process::id()));
        let _ = std::fs::remove_file(&path);
        path
    }

    fn wait_for_file_lines(path: &std::path::Path, expected: &[&str]) -> bool {
        let end = Instant::now() + Duration::from_secs(5);
        while Instant::now() < end {
            let text = std::fs::read_to_string(path).unwrap_or_default();
            if text.lines().eq(expected.iter().copied()) {
                return true;
            }
            thread::sleep(Duration::from_millis(10));
        }
        false
    }

    const ONE_SNAPSHOT: &str = r#"echo '{"sessions":[]}'; "#;

    #[test]
    fn send_line_reaches_the_child_stdin() {
        let file = scratch_file("reach");
        let script = format!(
            "{ONE_SNAPSHOT}while read l; do echo \"$l\" >> '{}'; done; sleep 30",
            file.display()
        );
        let handle = start(sh(&script), || {}, |_| {});
        assert!(wait_for(&handle, |s| s.counter == 1));
        assert!(handle.send_line("jump 42"));
        assert!(handle.send_line("jump 43"));
        let ok = wait_for_file_lines(&file, &["jump 42", "jump 43"]);
        handle.stop();
        let _ = std::fs::remove_file(&file);
        assert!(ok, "child did not receive both lines");
    }

    #[test]
    fn send_line_fails_without_a_live_child() {
        let handle = start(sh("exit 0"), || {}, |_| {});
        assert!(wait_for(&handle, is_retrying));
        assert!(!handle.send_line("jump 1"));

        let missing = start(vec!["agents-monitor-no-such-program".into()], || {}, |_| {});
        assert!(wait_for(&missing, is_retrying));
        assert!(!missing.send_line("jump 1"));
    }

    #[test]
    fn reconnect_gets_a_fresh_stdin() {
        let file = scratch_file("fresh");
        // Each connection takes exactly one line and exits.
        let script = format!("{ONE_SNAPSHOT}read l; echo \"$l\" >> '{}'", file.display());
        let handle = start(sh(&script), || {}, |_| {});
        assert!(wait_for(&handle, |s| s.counter == 1));
        assert!(handle.send_line("first"));
        assert!(wait_for(&handle, is_retrying));
        assert!(!handle.send_line("lost"));
        // The next connection starts after the first backoff.
        assert!(wait_for(&handle, |s| s.counter == 2));
        assert!(handle.send_line("second"));
        let ok = wait_for_file_lines(&file, &["first", "second"]);
        handle.stop();
        let _ = std::fs::remove_file(&file);
        assert!(ok, "second connection did not get its own stdin");
    }

    fn process_exists(pid: u32) -> bool {
        Command::new("kill")
            .args(["-0", &pid.to_string()])
            .stderr(Stdio::null())
            .status()
            .is_ok_and(|s| s.success())
    }

    #[test]
    fn stop_kills_the_child_quickly() {
        let handle = start(sh("exec sleep 30"), || {}, |_| {});
        let end = Instant::now() + Duration::from_secs(5);
        let pid = loop {
            if let Some(child) = lock(&handle.child).as_ref() {
                break child.id();
            }
            assert!(Instant::now() < end, "child did not start");
            thread::sleep(Duration::from_millis(10));
        };
        assert!(process_exists(pid));

        let begin = Instant::now();
        handle.stop();
        handle.stop(); // idempotent
        let end = begin + Duration::from_secs(2);
        while process_exists(pid) && Instant::now() < end {
            thread::sleep(Duration::from_millis(10));
        }
        assert!(!process_exists(pid), "child is still running");
        assert!(begin.elapsed() < Duration::from_secs(2));
    }
}
