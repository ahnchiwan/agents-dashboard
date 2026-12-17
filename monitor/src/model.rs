//! The subset of the `agents-dashboard --json-stream` snapshot this app
//! reads. Unknown fields are ignored and missing ones take defaults, so the
//! app keeps working across dashboard versions.

use serde::Deserialize;

#[derive(Debug, Clone, Default, Deserialize)]
#[serde(default)]
pub struct Snapshot {
    pub generated_at_ms: u64,
    pub interval_ms: u64,
    pub sessions: Vec<Session>,
    pub rate_limits: Vec<RateLimit>,
}

#[derive(Debug, Clone, Default, Deserialize)]
#[serde(default)]
pub struct Session {
    pub agent_cli: String,
    pub pid: u32,
    pub session_id: String,
    pub project_name: String,
    pub session_name: String,
    pub status: String,
    pub model: String,
    pub effort: String,
    pub context_percent: f64,
    pub context_window: u64,
    pub total_tokens: u64,
    pub summary: String,
    pub current_task: Option<String>,
    pub subagents: Vec<SubAgent>,
    pub chat_messages: Vec<ChatMessage>,
}

#[derive(Debug, Clone, Default, Deserialize)]
#[serde(default)]
pub struct SubAgent {
    pub name: String,
    pub status: String,
    pub tokens: u64,
}

#[derive(Debug, Clone, Default, Deserialize)]
#[serde(default)]
pub struct ChatMessage {
    pub role: String,
    pub text: String,
}

#[derive(Debug, Clone, Default, Deserialize)]
#[serde(default)]
pub struct RateLimit {
    pub source: String,
    pub five_hour_pct: Option<f64>,
    pub five_hour_resets_at: Option<u64>,
    pub seven_day_pct: Option<f64>,
    pub seven_day_resets_at: Option<u64>,
    pub updated_at: Option<u64>,
}

/// Status groups shared with the dashboard TUI, in list order.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum Group {
    Reply,
    Working,
    Wait,
    Unknown,
    Done,
}

impl Group {
    pub fn of(status: &str) -> Self {
        match status {
            "AwaitingInput" => Group::Reply,
            "Thinking" | "Executing" => Group::Working,
            "Waiting" | "RateLimited" => Group::Wait,
            "Done" => Group::Done,
            _ => Group::Unknown,
        }
    }

    pub fn label(self) -> &'static str {
        match self {
            Group::Reply => "Reply",
            Group::Working => "Working",
            Group::Wait => "Wait",
            Group::Unknown => "Unknown",
            Group::Done => "Done",
        }
    }
}

impl Session {
    pub fn group(&self) -> Group {
        Group::of(&self.status)
    }

    /// Session name, or `--` when the session has none.
    pub fn display_name(&self) -> &str {
        let name = self.session_name.trim();
        if name.is_empty() {
            "--"
        } else {
            name
        }
    }

    /// Stable identity across snapshots.
    #[allow(dead_code)] // used by the notifier in a later phase
    pub fn key(&self) -> String {
        if self.session_id.is_empty() {
            format!("pid:{}", self.pid)
        } else {
            self.session_id.clone()
        }
    }

    #[allow(dead_code)] // used by the window in a later phase
    pub fn running_subagents(&self) -> usize {
        self.subagents
            .iter()
            .filter(|a| a.status == "working" || a.status == "in_progress")
            .count()
    }
}

/// Sessions ordered Reply, Working, Wait, Unknown, Done, keeping the
/// dashboard's order within each group.
pub fn ordered(sessions: &[Session]) -> Vec<&Session> {
    let mut list: Vec<&Session> = sessions.iter().collect();
    list.sort_by_key(|s| s.group());
    list
}

pub fn parse_line(line: &str) -> Result<Snapshot, serde_json::Error> {
    serde_json::from_str(line)
}

#[cfg(test)]
mod tests {
    use super::*;

    const SAMPLE: &str = include_str!("../tests/fixtures/snapshot.json");

    #[test]
    fn parses_a_synthetic_snapshot_and_ignores_unknown_fields() {
        let snap = parse_line(SAMPLE).unwrap();
        assert_eq!(snap.sessions.len(), 4);
        assert_eq!(snap.rate_limits.len(), 2);
        let first = &snap.sessions[0];
        assert_eq!(first.display_name(), "Refactor parser");
        assert_eq!(first.group(), Group::Working);
        assert_eq!(first.running_subagents(), 1);
        assert_eq!(snap.sessions[3].display_name(), "--");
    }

    #[test]
    fn missing_fields_take_defaults() {
        let snap = parse_line(r#"{"sessions":[{"pid":7}]}"#).unwrap();
        assert_eq!(snap.sessions[0].key(), "pid:7");
        assert_eq!(snap.sessions[0].group(), Group::Unknown);
        assert!(snap.rate_limits.is_empty());
    }

    #[test]
    fn orders_sessions_by_status_group() {
        let snap = parse_line(SAMPLE).unwrap();
        let order: Vec<Group> = ordered(&snap.sessions).iter().map(|s| s.group()).collect();
        assert_eq!(
            order,
            vec![Group::Reply, Group::Working, Group::Wait, Group::Done]
        );
    }

    #[test]
    fn rejects_non_json_lines() {
        assert!(parse_line("Welcome to the server").is_err());
    }
}
