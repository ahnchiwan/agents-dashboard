//! Tracks each session's stable group across snapshots and keeps the
//! "finished" markers. A session's group only counts as changed once the new
//! group was seen in two consecutive snapshots, so flapping is ignored.

use crate::connection::lock;
use crate::model::{Group, Session};
use std::collections::{HashMap, HashSet};
use std::sync::{Arc, Mutex};

/// What the tracker needs to know about one session in a snapshot.
#[derive(Debug, Clone)]
pub struct Observed {
    pub key: String,
    pub group: Group,
}

impl Observed {
    pub fn of(s: &Session) -> Self {
        Self {
            key: s.key(),
            group: s.group(),
        }
    }
}

/// Stable-group counts, for the tray icon.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct Summary {
    pub total: usize,
    pub reply: usize,
    pub working: usize,
    pub wait: usize,
}

impl Summary {
    /// The group that decides the tray icon color, if any session is in one.
    #[allow(dead_code)] // Used by the Windows-only tray implementation.
    pub fn urgent(&self) -> Option<Group> {
        if self.reply > 0 {
            Some(Group::Reply)
        } else if self.working > 0 {
            Some(Group::Working)
        } else if self.wait > 0 {
            Some(Group::Wait)
        } else {
            None
        }
    }
}

/// Keys of sessions that finished their work (Working to Wait) and were not
/// acknowledged yet. The tracker sets and clears markers on the worker
/// thread, so they are set even while the window is hidden; the UI reads
/// them and clears one when its card is clicked.
#[derive(Clone, Default)]
pub struct Finished(Arc<Mutex<HashSet<String>>>);

impl Finished {
    pub fn contains(&self, key: &str) -> bool {
        lock(&self.0).contains(key)
    }

    /// Drop the marker of `key` (the user acknowledged it).
    pub fn clear(&self, key: &str) {
        lock(&self.0).remove(key);
    }

    fn insert(&self, key: &str) {
        lock(&self.0).insert(key.to_string());
    }

    fn retain(&self, keep: impl Fn(&str) -> bool) {
        lock(&self.0).retain(|key| keep(key));
    }
}

struct Entry {
    /// The group the session has been in for at least two snapshots.
    stable: Group,
    /// A different group seen in the last snapshot only.
    pending: Option<Group>,
}

#[derive(Default)]
pub struct Tracker {
    entries: HashMap<String, Entry>,
    finished: Finished,
}

impl Tracker {
    pub fn new() -> Self {
        Self::default()
    }

    /// The finished markers this tracker maintains, for the UI.
    pub fn finished(&self) -> Finished {
        self.finished.clone()
    }

    /// Forget all sessions: the next snapshot only sets a new baseline.
    /// Markers stay until that snapshot shows their session is gone or no
    /// longer waiting.
    pub fn reset(&mut self) {
        self.entries.clear();
    }

    /// Feed one snapshot. A session seen for the first time (including every
    /// session of the first snapshot after a reset) only sets its baseline.
    pub fn observe(&mut self, sessions: &[Observed]) {
        let present: HashSet<&str> = sessions.iter().map(|s| s.key.as_str()).collect();
        self.entries.retain(|key, _| present.contains(key.as_str()));
        self.finished.retain(|key| present.contains(key));

        for s in sessions {
            let Some(entry) = self.entries.get_mut(&s.key) else {
                let entry = Entry {
                    stable: s.group,
                    pending: None,
                };
                self.entries.insert(s.key.clone(), entry);
                if s.group != Group::Wait {
                    self.finished.clear(&s.key);
                }
                continue;
            };
            if s.group == entry.stable {
                entry.pending = None;
                continue;
            }
            if entry.pending != Some(s.group) {
                entry.pending = Some(s.group);
                continue;
            }
            let from = std::mem::replace(&mut entry.stable, s.group);
            entry.pending = None;
            if from == Group::Wait {
                self.finished.clear(&s.key);
            }
            if (from, s.group) == (Group::Working, Group::Wait) {
                self.finished.insert(&s.key);
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const KEY: &str = "session-1";

    fn observed(group: Group) -> Observed {
        Observed {
            key: KEY.to_string(),
            group,
        }
    }

    fn feed(tracker: &mut Tracker, group: Group) {
        tracker.observe(&[observed(group)]);
    }

    fn finish(tracker: &mut Tracker) {
        feed(tracker, Group::Working);
        feed(tracker, Group::Wait);
        feed(tracker, Group::Wait);
    }

    #[test]
    fn finished_marker_needs_two_snapshots() {
        let mut tracker = Tracker::new();
        let finished = tracker.finished();
        feed(&mut tracker, Group::Working);
        feed(&mut tracker, Group::Wait);
        assert!(!finished.contains(KEY));
        feed(&mut tracker, Group::Wait);
        assert!(finished.contains(KEY));
    }

    #[test]
    fn wait_working_wait_sets_the_marker() {
        let mut tracker = Tracker::new();
        let finished = tracker.finished();
        feed(&mut tracker, Group::Wait);
        feed(&mut tracker, Group::Working);
        feed(&mut tracker, Group::Working);
        feed(&mut tracker, Group::Wait);
        assert!(!finished.contains(KEY));
        feed(&mut tracker, Group::Wait);
        assert!(finished.contains(KEY));
    }

    #[test]
    fn click_clears_the_marker() {
        let mut tracker = Tracker::new();
        let finished = tracker.finished();
        finish(&mut tracker);
        finished.clear(KEY);
        assert!(!finished.contains(KEY));
        feed(&mut tracker, Group::Wait);
        assert!(!finished.contains(KEY));
    }

    #[test]
    fn leaving_wait_clears_the_marker() {
        for next in [Group::Working, Group::Reply] {
            let mut tracker = Tracker::new();
            let finished = tracker.finished();
            finish(&mut tracker);
            feed(&mut tracker, next);
            assert!(finished.contains(KEY), "one snapshot is not enough");
            feed(&mut tracker, next);
            assert!(!finished.contains(KEY));
        }
    }

    #[test]
    fn single_snapshot_flapping_sets_no_marker() {
        let mut tracker = Tracker::new();
        let finished = tracker.finished();
        feed(&mut tracker, Group::Working);
        feed(&mut tracker, Group::Wait);
        feed(&mut tracker, Group::Working);
        feed(&mut tracker, Group::Wait);
        feed(&mut tracker, Group::Working);
        assert!(!finished.contains(KEY));
    }

    #[test]
    fn baseline_sets_no_marker() {
        let mut tracker = Tracker::new();
        let finished = tracker.finished();
        feed(&mut tracker, Group::Wait);
        assert!(!finished.contains(KEY));
        tracker.reset();
        feed(&mut tracker, Group::Wait);
        assert!(!finished.contains(KEY));
    }

    #[test]
    fn reset_makes_next_snapshot_a_baseline() {
        let mut tracker = Tracker::new();
        let finished = tracker.finished();
        feed(&mut tracker, Group::Working);
        tracker.reset();
        feed(&mut tracker, Group::Wait);
        feed(&mut tracker, Group::Wait);
        assert!(!finished.contains(KEY));
    }

    #[test]
    fn disappearing_session_clears_the_marker() {
        let mut tracker = Tracker::new();
        let finished = tracker.finished();
        finish(&mut tracker);
        assert!(finished.contains(KEY));
        tracker.observe(&[]);
        assert!(!finished.contains(KEY));
    }

    #[test]
    fn marker_survives_a_reconnect_while_waiting() {
        let mut tracker = Tracker::new();
        let finished = tracker.finished();
        finish(&mut tracker);
        tracker.reset();
        assert!(finished.contains(KEY));
        feed(&mut tracker, Group::Wait);
        assert!(finished.contains(KEY));
        // A session that is no longer waiting after the reconnect is dropped.
        tracker.reset();
        feed(&mut tracker, Group::Working);
        assert!(!finished.contains(KEY));
    }
}
