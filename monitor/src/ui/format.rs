//! Pure helpers for the window: quota values, token counts, model names and
//! connection text. Free of egui so they can be unit-tested.

use crate::connection::ConnState;
use crate::model::{RateLimit, SubAgent};
use chrono::{DateTime, TimeZone};
use std::fmt::Display;

/// At or below this remaining percentage a quota value is shown as low.
const LOW_PCT: u32 = 20;
/// Above this remaining percentage a quota value is shown as plentiful.
const GOOD_PCT: u32 = 50;

/// Remaining percent (`100 - used`, clamped and rounded). `None` when the
/// value is missing or its window already reset, so the number is stale.
pub fn remaining_pct(used: Option<f64>, resets_at: Option<u64>, now: u64) -> Option<u32> {
    if resets_at.is_some_and(|t| t <= now) {
        return None;
    }
    used.map(|u| (100.0 - u).clamp(0.0, 100.0).round() as u32)
}

/// Local `HH:MM` of a reset time in unix seconds, or `None` when it is
/// missing or not in the future.
pub fn reset_clock<Tz>(resets_at: Option<u64>, now: u64, tz: &Tz) -> Option<String>
where
    Tz: TimeZone,
    Tz::Offset: Display,
{
    let at = resets_at.filter(|&t| t > now)?;
    let time = DateTime::from_timestamp(i64::try_from(at).ok()?, 0)?;
    Some(time.with_timezone(tz).format("%H:%M").to_string())
}

/// How a piece of a quota line is colored.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Tone {
    Plain,
    /// More than 50% left.
    Good,
    /// 21% to 50% left.
    Ok,
    /// 20% or less left.
    Low,
    Muted,
}

fn value(pct: Option<u32>) -> (String, Tone) {
    match pct {
        Some(p) if p <= LOW_PCT => (format!("{p:>2}%"), Tone::Low),
        Some(p) if p > GOOD_PCT => (format!("{p:>2}%"), Tone::Good),
        Some(p) => (format!("{p:>2}%"), Tone::Ok),
        None => ("---".to_string(), Tone::Muted),
    }
}

/// The pieces of a quota line after its label, e.g.
/// `5h 65%  week 88% | 5h reset 14:00`.
pub fn quota_segments<Tz>(limit: Option<&RateLimit>, now: u64, tz: &Tz) -> Vec<(String, Tone)>
where
    Tz: TimeZone,
    Tz::Offset: Display,
{
    let five = limit.and_then(|l| remaining_pct(l.five_hour_pct, l.five_hour_resets_at, now));
    let week = limit.and_then(|l| remaining_pct(l.seven_day_pct, l.seven_day_resets_at, now));
    let reset = limit.and_then(|l| reset_clock(l.five_hour_resets_at, now, tz));
    let (five, five_tone) = value(five);
    let (week, week_tone) = value(week);
    let (reset, reset_tone) = match reset {
        Some(r) => (r, Tone::Plain),
        None => ("---".to_string(), Tone::Muted),
    };
    vec![
        ("5h ".to_string(), Tone::Plain),
        (five, five_tone),
        ("  week ".to_string(), Tone::Plain),
        (week, week_tone),
        (" | 5h reset ".to_string(), Tone::Plain),
        (reset, reset_tone),
    ]
}

/// Token count like the statusline: `12k` below one million, else `1.3M`;
/// `---` for zero (missing).
pub fn fmt_tok(v: u64) -> String {
    if v == 0 {
        "---".to_string()
    } else if v < 1_000_000 {
        format!("{}k", (v + 500) / 1000)
    } else {
        let tenths = (v + 50_000) / 100_000;
        format!("{}.{}M", tenths / 10, tenths % 10)
    }
}

/// `claude-opus-4-6` -> `Opus 4.6`; anything else is returned as-is.
pub fn model_short(id: &str) -> String {
    let base = id.split('[').next().unwrap_or(id);
    let mut parts = base.split('-');
    if parts.next() == Some("claude") {
        if let (Some(family), Some(major), Some(minor)) = (parts.next(), parts.next(), parts.next())
        {
            let digits = |s: &str| !s.is_empty() && s.bytes().all(|b| b.is_ascii_digit());
            // A date suffix such as `-20250101` is not a minor version.
            if digits(major) && digits(minor) && minor.len() <= 2 {
                let mut chars = family.chars();
                if let Some(first) = chars.next() {
                    let family: String = first.to_uppercase().chain(chars).collect();
                    return format!("{family} {major}.{minor}");
                }
            }
        }
    }
    id.to_string()
}

/// Tokens used so far, from the context percentage and window size.
pub fn context_used(percent: f64, window: u64) -> u64 {
    (percent / 100.0 * window as f64).max(0.0).round() as u64
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Level {
    Normal,
    Mid,
    High,
}

pub fn context_level(percent: f64) -> Level {
    if percent >= 80.0 {
        Level::High
    } else if percent >= 50.0 {
        Level::Mid
    } else {
        Level::Normal
    }
}

/// One `└ name` line per running subagent, at most `max`, then a
/// `└ … and N more` line for the rest. Done subagents are not listed.
pub fn running_agent_lines(agents: &[SubAgent], max: usize) -> Vec<String> {
    let running: Vec<&SubAgent> = agents.iter().filter(|a| a.is_running()).collect();
    let mut lines: Vec<String> = running
        .iter()
        .take(max)
        .map(|a| {
            let name = a.name.split_whitespace().collect::<Vec<_>>().join(" ");
            format!("  \u{2514} {name}")
        })
        .collect();
    if running.len() > max {
        lines.push(format!(
            "  \u{2514} \u{2026} and {} more",
            running.len() - max
        ));
    }
    lines
}

/// The connection line of the top bar.
pub fn connection_text(state: &ConnState, sessions: usize) -> String {
    match state {
        ConnState::Connecting => "Connecting".to_string(),
        ConnState::Connected => format!("Connected \u{b7} {sessions} sessions"),
        ConnState::Retrying { reason, retry_in } => {
            format!("Retrying in {}s: {reason}", retry_in.as_secs_f64().ceil())
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::model;
    use chrono::{FixedOffset, Utc};
    use std::time::Duration;

    const SAMPLE: &str = include_str!("../../tests/fixtures/snapshot.json");
    /// 2026-01-01T00:00:00Z, the fixture's `generated_at_ms` in seconds.
    const NOW: u64 = 1_767_225_600;

    fn line(segments: Vec<(String, Tone)>) -> String {
        segments.into_iter().map(|(s, _)| s).collect()
    }

    #[test]
    fn remaining_pct_rounds_clamps_and_hides_stale_values() {
        assert_eq!(remaining_pct(Some(35.0), Some(NOW + 60), NOW), Some(65));
        assert_eq!(remaining_pct(Some(34.6), None, NOW), Some(65));
        assert_eq!(remaining_pct(Some(120.0), Some(NOW + 60), NOW), Some(0));
        assert_eq!(remaining_pct(Some(-5.0), Some(NOW + 60), NOW), Some(100));
        assert_eq!(remaining_pct(None, Some(NOW + 60), NOW), None);
        assert_eq!(remaining_pct(Some(35.0), Some(NOW), NOW), None);
        assert_eq!(remaining_pct(Some(35.0), Some(NOW - 1), NOW), None);
    }

    #[test]
    fn reset_clock_uses_the_given_zone_and_hides_past_times() {
        let utc = Utc;
        let plus9 = FixedOffset::east_opt(9 * 3600).unwrap();
        assert_eq!(
            reset_clock(Some(NOW + 14_400), NOW, &utc).as_deref(),
            Some("04:00")
        );
        assert_eq!(
            reset_clock(Some(NOW + 14_400), NOW, &plus9).as_deref(),
            Some("13:00")
        );
        assert_eq!(reset_clock(Some(NOW), NOW, &utc), None);
        assert_eq!(reset_clock(None, NOW, &utc), None);
    }

    #[test]
    fn quota_lines_match_the_fixture() {
        let snap = model::parse_line(SAMPLE).unwrap();
        let claude = quota_segments(Some(&snap.rate_limits[0]), NOW, &Utc);
        assert_eq!(line(claude), "5h 65%  week 88% | 5h reset 04:00");
        let codex = quota_segments(Some(&snap.rate_limits[1]), NOW, &Utc);
        assert_eq!(line(codex), "5h 91%  week 86% | 5h reset 05:00");
    }

    #[test]
    fn quota_values_are_right_aligned_and_flagged_when_low() {
        let limit = model::RateLimit {
            five_hour_pct: Some(95.0),
            five_hour_resets_at: Some(NOW + 60),
            seven_day_pct: Some(100.0),
            seven_day_resets_at: Some(NOW + 60),
            ..Default::default()
        };
        let segments = quota_segments(Some(&limit), NOW, &Utc);
        assert_eq!(segments[1], (" 5%".to_string(), Tone::Low));
        assert_eq!(segments[3], (" 0%".to_string(), Tone::Low));
    }

    #[test]
    fn quota_values_are_toned_by_remaining_percent() {
        let tone_for = |used: f64| {
            let limit = model::RateLimit {
                five_hour_pct: Some(used),
                five_hour_resets_at: Some(NOW + 60),
                ..Default::default()
            };
            quota_segments(Some(&limit), NOW, &Utc)[1].1
        };
        // Remaining 100, 51 -> good; 50, 21 -> ok; 20, 0 -> low.
        assert_eq!(tone_for(0.0), Tone::Good);
        assert_eq!(tone_for(49.0), Tone::Good);
        assert_eq!(tone_for(50.0), Tone::Ok);
        assert_eq!(tone_for(79.0), Tone::Ok);
        assert_eq!(tone_for(80.0), Tone::Low);
        assert_eq!(tone_for(100.0), Tone::Low);
    }

    #[test]
    fn missing_limit_or_stale_reset_shows_dashes() {
        let expected = "5h ---  week --- | 5h reset ---";
        assert_eq!(line(quota_segments(None, NOW, &Utc)), expected);
        let stale = model::RateLimit {
            five_hour_pct: Some(10.0),
            five_hour_resets_at: Some(NOW - 10),
            seven_day_pct: Some(10.0),
            seven_day_resets_at: Some(NOW - 10),
            ..Default::default()
        };
        assert_eq!(line(quota_segments(Some(&stale), NOW, &Utc)), expected);
    }

    #[test]
    fn fmt_tok_matches_the_statusline() {
        assert_eq!(fmt_tok(0), "---");
        assert_eq!(fmt_tok(499), "0k");
        assert_eq!(fmt_tok(12_000), "12k");
        assert_eq!(fmt_tok(12_500), "13k");
        assert_eq!(fmt_tok(1_000_000), "1.0M");
        assert_eq!(fmt_tok(1_250_000), "1.3M");
        assert_eq!(fmt_tok(12_340_000), "12.3M");
    }

    #[test]
    fn model_short_parses_claude_ids_only() {
        assert_eq!(model_short("claude-opus-4-6"), "Opus 4.6");
        assert_eq!(model_short("claude-sonnet-4-6[1m]"), "Sonnet 4.6");
        assert_eq!(model_short("claude-sonnet-4-5-20250929"), "Sonnet 4.5");
        assert_eq!(model_short("claude-haiku-4-5"), "Haiku 4.5");
        assert_eq!(
            model_short("claude-opus-4-20250514"),
            "claude-opus-4-20250514"
        );
        assert_eq!(model_short("claude-3-5-sonnet"), "claude-3-5-sonnet");
        assert_eq!(model_short("gpt-5.4"), "gpt-5.4");
        assert_eq!(model_short(""), "");
    }

    #[test]
    fn context_usage_and_levels() {
        assert_eq!(context_used(42.5, 1_000_000), 425_000);
        assert_eq!(context_used(-1.0, 1_000_000), 0);
        assert_eq!(context_level(49.9), Level::Normal);
        assert_eq!(context_level(50.0), Level::Mid);
        assert_eq!(context_level(79.9), Level::Mid);
        assert_eq!(context_level(80.0), Level::High);
    }

    #[test]
    fn connection_text_wording() {
        assert_eq!(connection_text(&ConnState::Connecting, 0), "Connecting");
        assert_eq!(
            connection_text(&ConnState::Connected, 4),
            "Connected \u{b7} 4 sessions"
        );
        let retrying = ConnState::Retrying {
            reason: "connection refused".to_string(),
            retry_in: Duration::from_millis(1500),
        };
        assert_eq!(
            connection_text(&retrying, 0),
            "Retrying in 2s: connection refused"
        );
    }

    #[test]
    fn lists_running_subagents_with_a_cap() {
        let agent = |name: &str, status: &str| model::SubAgent {
            name: name.to_string(),
            status: status.to_string(),
            tokens: 0,
        };
        let mut agents = vec![agent("done one", "done")];
        agents.extend((1..=7).map(|i| agent(&format!("worker {i}"), "working")));
        let lines = running_agent_lines(&agents, 5);
        assert_eq!(lines.len(), 6);
        assert_eq!(lines[0], "  \u{2514} worker 1");
        assert_eq!(lines[5], "  \u{2514} \u{2026} and 2 more");
        assert!(running_agent_lines(&agents[..1], 5).is_empty());
    }
}
