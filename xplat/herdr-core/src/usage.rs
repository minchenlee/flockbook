//! How much of a subscription's allowance is left (Swift: `Usage.swift`). Only numbers the provider itself reports
//! are read; nothing is estimated from token counts.
//!
//! - Claude Code: `rate_limits` in the status line JSON that Flockbook's wrapper saves per session
//!   (`StatusLineFolder`). Claude Code sends it to Pro, Max and Ultra subscribers after a session's first API response.
//! - Codex: `rate_limits` in the `token_count` events of its rollout logs.
//!
//! An account's allowance is the same in every session, so the newest reading of any session is the one shown.

use crate::statusline::{ClaudeStatusInfo, StatusLineFolder};
use chrono::DateTime;
use serde_json::Value;
use std::path::{Path, PathBuf};
use std::time::SystemTime;

/// One window of an allowance: how long it is, how much is used, and when it starts over.
#[derive(Clone, Debug, PartialEq)]
pub struct UsageWindow {
    /// The window's length in minutes: 300 (5 hours), 10080 (7 days).
    pub minutes: i64,
    /// 0 to 100.
    pub used: f64,
    /// Unix seconds; None when the provider did not say.
    pub resets_at: Option<i64>,
}

impl UsageWindow {
    /// Whole percent left, 0 to 100.
    pub fn left(&self) -> i64 {
        (100.0 - self.used).round().clamp(0.0, 100.0) as i64
    }

    /// "5h", "7d", "90m".
    pub fn label(&self) -> String {
        label(self.minutes)
    }

    /// The lowest of 20, 10 and 5 that `left` is at or under; None above 20. A notice goes out once per level.
    pub fn level(&self) -> Option<i64> {
        level(self.left())
    }
}

pub const LEVELS: [i64; 3] = [20, 10, 5];

pub fn level(left: i64) -> Option<i64> {
    LEVELS.iter().copied().filter(|l| left <= *l).min()
}

pub fn label(minutes: i64) -> String {
    if minutes > 0 && minutes % 1440 == 0 {
        format!("{}d", minutes / 1440)
    } else if minutes > 0 && minutes % 60 == 0 {
        format!("{}h", minutes / 60)
    } else {
        format!("{minutes}m")
    }
}

/// "4d 3h", "2h 14m", "12m", "now": the time from `now` to `resets_at` (Unix seconds), two units at most.
pub fn countdown(resets_at: i64, now: i64) -> String {
    let s = resets_at - now;
    if s < 60 {
        return "now".into();
    }
    let (d, h, m) = (s / 86_400, (s % 86_400) / 3600, (s % 3600) / 60);
    if d > 0 {
        if h > 0 {
            format!("{d}d {h}h")
        } else {
            format!("{d}d")
        }
    } else if h > 0 {
        if m > 0 {
            format!("{h}h {m}m")
        } else {
            format!("{h}h")
        }
    } else {
        format!("{m}m")
    }
}

/// An account's newest reading.
#[derive(Clone, Debug, PartialEq)]
pub struct UsageReading {
    /// "claude" or "codex".
    pub agent: String,
    /// "statusline" or "rollout".
    pub source: String,
    /// Shortest window first. Never empty.
    pub windows: Vec<UsageWindow>,
    /// When the provider said it, Unix seconds.
    pub at: i64,
}

impl UsageReading {
    /// The window with the least left; the shorter one on a tie.
    pub fn tightest(&self) -> Option<&UsageWindow> {
        self.windows.iter().min_by_key(|w| (w.left(), w.minutes))
    }
}

fn number(v: Option<&Value>) -> Option<f64> {
    v.and_then(Value::as_f64).filter(|d| d.is_finite())
}

fn window(o: Option<&Value>, minutes: i64, used_key: &str, now: i64) -> Option<UsageWindow> {
    let o = o?.as_object()?;
    let used = number(o.get(used_key))?.clamp(0.0, 100.0);
    let resets_at = number(o.get("resets_at")).map(|d| d as i64).filter(|t| *t > 0);
    if minutes <= 0 {
        return None;
    }
    // A window whose reset time has passed has started again: nothing of it is used yet, and when it starts
    // again next is not known until the provider says (the Mac app's rule too).
    if resets_at.is_some_and(|t| t <= now) {
        return Some(UsageWindow { minutes, used: 0.0, resets_at: None });
    }
    Some(UsageWindow { minutes, used, resets_at })
}

fn sorted(mut w: Vec<UsageWindow>) -> Vec<UsageWindow> {
    w.sort_by_key(|x| x.minutes);
    w.dedup_by_key(|x| x.minutes);
    w
}

/// The windows in Claude Code's status line JSON (`rate_limits.five_hour`, `rate_limits.seven_day`); empty when it
/// has none (an API key, a session before its first response, a plan without them).
pub fn claude_windows(json: &[u8], now: i64) -> Vec<UsageWindow> {
    if json.len() > ClaudeStatusInfo::MAX_BYTES {
        return vec![];
    }
    let Ok(Value::Object(o)) = serde_json::from_slice::<Value>(json) else { return vec![] };
    let Some(rl) = o.get("rate_limits").and_then(Value::as_object) else { return vec![] };
    sorted([("five_hour", 300), ("seven_day", 10_080)].iter().filter_map(|(k, m)| window(rl.get(*k), *m, "used_percentage", now)).collect())
}

/// One rollout line's limits: whose they are (`limit_id`; None or "codex" is the account's own), their name when the
/// line gives one (`limit_name`), the windows, and when the line was written (Unix seconds). None when the line is
/// not a `token_count` event with limits.
pub struct CodexLimit {
    pub id: Option<String>,
    pub name: Option<String>,
    pub windows: Vec<UsageWindow>,
    pub at: Option<i64>,
}

pub fn codex_limit(line: &str, now: i64) -> Option<CodexLimit> {
    if !line.contains("\"rate_limits\"") {
        return None;
    }
    let Ok(Value::Object(o)) = serde_json::from_str::<Value>(line) else { return None };
    let p = o.get("payload")?.as_object()?;
    if p.get("type").and_then(Value::as_str) != Some("token_count") {
        return None;
    }
    let rl = p.get("rate_limits")?.as_object()?;
    let text = |k: &str| rl.get(k).and_then(Value::as_str).map(str::trim).filter(|s| !s.is_empty() && s.len() <= 80).map(String::from);
    let w: Vec<UsageWindow> = ["primary", "secondary"]
        .iter()
        .filter_map(|k| {
            let minutes = number(rl.get(*k)?.get("window_minutes"))? as i64;
            window(rl.get(*k), minutes, "used_percent", now)
        })
        .collect();
    if w.is_empty() {
        return None;
    }
    let at = o.get("timestamp").and_then(Value::as_str).and_then(|t| DateTime::parse_from_rfc3339(t).ok()).map(|t| t.timestamp());
    Some(CodexLimit { id: text("limit_id"), name: text("limit_name"), windows: sorted(w), at })
}

/// The account's windows of one rollout line, and when it was written; None for another line, or for a limit with
/// another `limit_id` than "codex" (one model's own: `codex_models`).
pub fn codex_windows(line: &str, now: i64) -> Option<(Vec<UsageWindow>, Option<i64>)> {
    let l = codex_limit(line, now)?;
    if l.id.as_deref().is_some_and(|id| id != "codex") {
        return None;
    }
    Some((l.windows, l.at))
}

fn secs(t: SystemTime) -> i64 {
    t.duration_since(SystemTime::UNIX_EPOCH).map(|d| d.as_secs() as i64).unwrap_or(0)
}

/// Regular files of `dir` (links are not followed) that `keep` takes, newest first, with their change time.
fn newest(dir: &Path, keep: impl Fn(&str) -> bool) -> Vec<(PathBuf, SystemTime, u64)> {
    let Ok(rd) = std::fs::read_dir(dir) else { return vec![] };
    let mut out: Vec<(PathBuf, SystemTime, u64)> = rd
        .filter_map(|e| e.ok())
        .filter(|e| e.file_name().to_str().is_some_and(&keep))
        .filter_map(|e| {
            let m = std::fs::symlink_metadata(e.path()).ok()?;
            m.file_type().is_file().then(|| Some((e.path(), m.modified().ok()?, m.len())))?
        })
        .collect();
    out.sort_by(|a, b| b.1.cmp(&a.1).then_with(|| a.0.cmp(&b.0)));
    out
}

/// The newest status line record in the wrapper's folder that has windows still running. Records older than the
/// folder's `MAX_AGE` are not read.
pub fn claude_latest(folder: &Path, now: SystemTime) -> Option<UsageReading> {
    let n = secs(now);
    for (path, t, len) in newest(folder, |f| f.ends_with(".json")) {
        if n - secs(t) > StatusLineFolder::MAX_AGE as i64 {
            break;
        }
        if len > ClaudeStatusInfo::MAX_BYTES as u64 {
            continue;
        }
        let Ok(data) = std::fs::read(&path) else { continue };
        let windows = claude_windows(&data, n);
        if !windows.is_empty() {
            return Some(UsageReading { agent: "claude".into(), source: "statusline".into(), windows, at: secs(t).min(n) });
        }
    }
    None
}

/// How many of the newest rollout logs are looked at, how much of each one's end, and how old one may be.
/// How many day folders are listed. A resumed session keeps writing the log in its first day's folder, so more
/// than the last few days are looked at; a log changed longer ago than `CODEX_MAX_AGE` is still not read.
pub const CODEX_DAYS: usize = 60;
pub const CODEX_FILES: usize = 6;
/// The most logs opened while looking for `CODEX_FILES` that have a reading: logs without one (a short `codex exec`,
/// a session that ended before its first answer) do not use up the `CODEX_FILES`.
pub const CODEX_OPENED: usize = 60;
pub const CODEX_TAIL: u64 = 512 * 1024;
pub const CODEX_MAX_AGE: i64 = 7 * 86_400;

/// The last `bytes` of a file as text.
fn tail(path: &Path, len: u64, bytes: u64) -> Option<String> {
    use std::io::{Read, Seek, SeekFrom};
    let mut f = std::fs::File::open(path).ok()?;
    f.seek(SeekFrom::Start(len.saturating_sub(bytes))).ok()?;
    let mut b = Vec::with_capacity(len.min(bytes) as usize);
    f.take(bytes).read_to_end(&mut b).ok()?;
    Some(String::from_utf8_lossy(&b).into_owned())
}

/// The day folders `sessions/YYYY/MM/DD`, newest first, at most `count`.
fn codex_days(sessions: &Path, count: usize) -> Vec<PathBuf> {
    fn numbered(dir: &Path, digits: usize) -> Vec<PathBuf> {
        let Ok(rd) = std::fs::read_dir(dir) else { return vec![] };
        let mut v: Vec<PathBuf> = rd
            .filter_map(|e| e.ok())
            .filter(|e| e.file_name().to_str().is_some_and(|n| n.len() == digits && n.bytes().all(|b| b.is_ascii_digit())))
            .map(|e| e.path())
            .filter(|p| std::fs::symlink_metadata(p).is_ok_and(|m| m.file_type().is_dir()))
            .collect();
        v.sort();
        v.reverse();
        v
    }
    let mut out = vec![];
    for y in numbered(sessions, 4) {
        for m in numbered(&y, 2) {
            for d in numbered(&m, 2) {
                out.push(d);
                if out.len() >= count {
                    return out;
                }
            }
        }
    }
    out
}

/// The newest reading in Codex's rollout logs under `sessions` (`~/.codex/sessions`): the last `token_count` event
/// with limits, of the newest logs of the last days.
pub fn codex_latest(sessions: &Path, now: SystemTime) -> Option<UsageReading> {
    let n = secs(now);
    let mut files: Vec<(PathBuf, SystemTime, u64)> =
        codex_days(sessions, CODEX_DAYS).iter().flat_map(|d| newest(d, |f| f.starts_with("rollout-") && f.ends_with(".jsonl"))).collect();
    files.sort_by(|a, b| b.1.cmp(&a.1).then_with(|| a.0.cmp(&b.0)));
    let mut best: Option<UsageReading> = None;
    let mut read = 0;
    for (path, t, len) in files.into_iter().take(CODEX_OPENED) {
        if n - secs(t) > CODEX_MAX_AGE || read >= CODEX_FILES {
            break;
        }
        let Some(text) = tail(&path, len, CODEX_TAIL) else { continue };
        let Some((windows, at)) = text.lines().rev().find_map(|l| codex_windows(l, n)) else { continue };
        read += 1;
        let at = at.unwrap_or_else(|| secs(t)).min(n);
        if best.as_ref().is_none_or(|b| at > b.at) {
            best = Some(UsageReading { agent: "codex".into(), source: "rollout".into(), windows, at });
        }
    }
    best
}

/// A limit that is one model's own (a `limit_id` other than "codex"), as Codex reports it beside the account's.
#[derive(Clone, Debug, PartialEq)]
pub struct ModelUsage {
    pub id: String,
    /// The name the provider gives it, when it gives one.
    pub name: Option<String>,
    pub windows: Vec<UsageWindow>,
    pub at: i64,
}

/// The newest reading of each model's own limit in the same logs `codex_latest` reads, by id.
pub fn codex_models(sessions: &Path, now: SystemTime) -> Vec<ModelUsage> {
    let n = secs(now);
    let mut files: Vec<(PathBuf, SystemTime, u64)> =
        codex_days(sessions, CODEX_DAYS).iter().flat_map(|d| newest(d, |f| f.starts_with("rollout-") && f.ends_with(".jsonl"))).collect();
    files.sort_by(|a, b| b.1.cmp(&a.1).then_with(|| a.0.cmp(&b.0)));
    let mut out: Vec<ModelUsage> = vec![];
    let mut read = 0;
    for (path, t, len) in files.into_iter().take(CODEX_OPENED) {
        if n - secs(t) > CODEX_MAX_AGE || read >= CODEX_FILES {
            break;
        }
        let Some(text) = tail(&path, len, CODEX_TAIL) else { continue };
        if text.lines().any(|l| codex_limit(l, n).is_some()) {
            read += 1;
        }
        let mut seen: Vec<String> = vec![];
        for l in text.lines().rev().filter_map(|l| codex_limit(l, n)) {
            let Some(id) = l.id.filter(|id| id != "codex") else { continue };
            // The last line of this log for the id is its newest here.
            if seen.contains(&id) {
                continue;
            }
            seen.push(id.clone());
            let at = l.at.unwrap_or_else(|| secs(t)).min(n);
            match out.iter_mut().find(|m| m.id == id) {
                Some(m) if m.at >= at => {}
                Some(m) => *m = ModelUsage { id, name: l.name, windows: l.windows, at },
                None => out.push(ModelUsage { id, name: l.name, windows: l.windows, at }),
            }
        }
    }
    out.sort_by(|a, b| a.id.cmp(&b.id));
    out
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::time::Duration;

    const NOW: i64 = 1_800_000_000;

    fn w(minutes: i64, used: f64, resets_at: i64) -> UsageWindow {
        UsageWindow { minutes, used, resets_at: Some(resets_at) }
    }

    #[test]
    fn claude_reads_both_windows() {
        let j = format!(r#"{{"session_id":"s","rate_limits":{{"five_hour":{{"used_percentage":23.5,"resets_at":{}}},"seven_day":{{"used_percentage":41.2,"resets_at":{}}}}}}}"#, NOW + 3600, NOW + 86_400);
        let v = claude_windows(j.as_bytes(), NOW);
        assert_eq!(v, vec![w(300, 23.5, NOW + 3600), w(10_080, 41.2, NOW + 86_400)]);
        assert_eq!((v[0].left(), v[1].left()), (77, 59), "23.5 used leaves 76.5, shown as 77");
        assert_eq!((v[0].label(), v[1].label()), ("5h".to_string(), "7d".to_string()));
    }

    #[test]
    fn claude_leaves_out_what_is_missing_or_over() {
        assert!(claude_windows(br#"{"session_id":"s"}"#, NOW).is_empty(), "an API key session has none");
        assert!(claude_windows(b"not json", NOW).is_empty());
        let j = format!(r#"{{"rate_limits":{{"five_hour":{{"used_percentage":90,"resets_at":{}}},"seven_day":{{"used_percentage":140}}}}}}"#, NOW - 1);
        assert_eq!(claude_windows(j.as_bytes(), NOW), vec![UsageWindow { minutes: 300, used: 0.0, resets_at: None }, UsageWindow { minutes: 10_080, used: 100.0, resets_at: None }], "a window past its reset has started again: none used, next reset unknown; over 100 is 100");
        let j = r#"{"rate_limits":{"five_hour":{"resets_at":1},"spend_limit":{"used_percentage":3}}}"#;
        assert!(claude_windows(j.as_bytes(), NOW).is_empty(), "no used_percentage, and a spend limit is not a window");
    }

    fn rollout(limit_id: Option<&str>, primary: (f64, i64, i64), secondary: Option<(f64, i64, i64)>) -> String {
        let win = |(u, m, r): (f64, i64, i64)| serde_json::json!({"used_percent": u, "window_minutes": m, "resets_at": r});
        let mut rl = serde_json::json!({"primary": win(primary)});
        if let Some(s) = secondary {
            rl["secondary"] = win(s);
        }
        if let Some(id) = limit_id {
            rl["limit_id"] = id.into();
        }
        serde_json::json!({"timestamp": "2027-01-15T08:00:00.000Z", "type": "event_msg", "payload": {"type": "token_count", "info": null, "rate_limits": rl}}).to_string()
    }

    #[test]
    fn codex_reads_a_token_count() {
        let (v, at) = codex_windows(&rollout(Some("codex"), (9.0, 300, NOW + 600), Some((14.0, 10_080, NOW + 7200))), NOW).unwrap();
        assert_eq!(v, vec![w(300, 9.0, NOW + 600), w(10_080, 14.0, NOW + 7200)]);
        assert_eq!(at, Some(1_800_000_000), "2027-01-15T08:00:00Z");
        let (v, _) = codex_windows(&rollout(None, (50.0, 10_080, NOW + 600), None), NOW).unwrap();
        assert_eq!(v, vec![w(10_080, 50.0, NOW + 600)], "a plan with the weekly window alone, as its primary");
    }

    #[test]
    fn codex_leaves_out_other_lines() {
        assert!(codex_windows(&rollout(Some("codex_bengalfox"), (9.0, 300, NOW + 600), None), NOW).is_none(), "one model's own limit");
        let (v, _) = codex_windows(&rollout(Some("codex"), (9.0, 300, NOW - 5), None), NOW).unwrap();
        assert_eq!(v, vec![UsageWindow { minutes: 300, used: 0.0, resets_at: None }], "past its reset: started again, all of it left");
        assert!(codex_windows(r#"{"type":"event_msg","payload":{"type":"agent_message","message":"\"rate_limits\""}}"#, NOW).is_none());
        assert!(codex_windows(r#"{"payload":{"type":"token_count","rate_limits":null}}"#, NOW).is_none());
    }

    #[test]
    fn labels_levels_and_countdowns() {
        assert_eq!((label(300), label(10_080), label(90), label(43_200)), ("5h".into(), "7d".into(), "90m".into(), "30d".into()));
        assert_eq!((level(21), level(20), level(11), level(10), level(5), level(0)), (None, Some(20), Some(20), Some(10), Some(5), Some(5)));
        assert_eq!(countdown(NOW + 4 * 86_400 + 3 * 3600 + 59, NOW), "4d 3h");
        assert_eq!(countdown(NOW + 2 * 86_400, NOW), "2d");
        assert_eq!(countdown(NOW + 2 * 3600 + 14 * 60, NOW), "2h 14m");
        assert_eq!(countdown(NOW + 3600, NOW), "1h");
        assert_eq!(countdown(NOW + 12 * 60 + 30, NOW), "12m");
        assert_eq!((countdown(NOW + 59, NOW), countdown(NOW - 9, NOW)), ("now".to_string(), "now".to_string()));
        let r = UsageReading { agent: "claude".into(), source: "statusline".into(), windows: vec![w(300, 40.0, 1), w(10_080, 95.0, 1)], at: 0 };
        assert_eq!(r.tightest().map(|x| x.minutes), Some(10_080), "the weekly window has less left");
    }

    fn touch(path: &Path, text: &str, at: i64) {
        std::fs::create_dir_all(path.parent().unwrap()).unwrap();
        std::fs::write(path, text).unwrap();
        let f = std::fs::File::options().write(true).open(path).unwrap();
        f.set_modified(SystemTime::UNIX_EPOCH + Duration::from_secs(at as u64)).unwrap();
    }

    #[test]
    fn the_newest_record_with_windows_wins() {
        let d = tempfile::tempdir().unwrap();
        let now = SystemTime::UNIX_EPOCH + Duration::from_secs(NOW as u64);
        assert_eq!(claude_latest(d.path(), now), None, "an empty folder");
        let rec = |used: f64| format!(r#"{{"session_id":"s","rate_limits":{{"five_hour":{{"used_percentage":{used},"resets_at":{}}}}}}}"#, NOW + 900);
        touch(&d.path().join("old.json"), &rec(10.0), NOW - 600);
        touch(&d.path().join("new.json"), &rec(30.0), NOW - 60);
        touch(&d.path().join("newest-without.json"), r#"{"session_id":"s"}"#, NOW - 5);
        touch(&d.path().join("x.out"), "not a record", NOW - 1);
        let r = claude_latest(d.path(), now).unwrap();
        assert_eq!((r.windows[0].used, r.at, r.source.as_str()), (30.0, NOW - 60, "statusline"));
        let e = tempfile::tempdir().unwrap();
        touch(&e.path().join("stale.json"), &rec(10.0), NOW - 25 * 3600);
        assert_eq!(claude_latest(e.path(), now), None, "older than a day");
    }

    #[test]
    fn the_newest_rollout_reading_wins() {
        let d = tempfile::tempdir().unwrap();
        let now = SystemTime::UNIX_EPOCH + Duration::from_secs(NOW as u64);
        assert_eq!(codex_latest(d.path(), now), None);
        let line = |used: f64, ts: &str| rollout(Some("codex"), (used, 300, NOW + 600), None).replace("2027-01-15T08:00:00.000Z", ts);
        touch(&d.path().join("2027/01/14/rollout-a.jsonl"), &format!("{}\n{}\n", line(5.0, "2027-01-14T10:00:00Z"), line(8.0, "2027-01-14T11:00:00Z")), NOW - 80_000);
        touch(&d.path().join("2027/01/15/rollout-b.jsonl"), &format!("{}\n{{\"type\":\"event_msg\",\"payload\":{{\"type\":\"agent_message\"}}}}\n", line(20.0, "2027-01-15T07:30:00Z")), NOW - 100);
        touch(&d.path().join("2027/01/15/rollout-c.jsonl"), "{\"type\":\"session_meta\"}\n", NOW - 10);
        touch(&d.path().join("2027/01/15/notes.txt"), &line(99.0, "2027-01-15T07:59:00Z"), NOW - 1);
        let r = codex_latest(d.path(), now).unwrap();
        assert_eq!((r.windows[0].used, r.at, r.agent.as_str(), r.source.as_str()), (20.0, NOW - 1800, "codex", "rollout"), "the last event of the newest log that has one");
    }

    #[test]
    fn a_resumed_session_in_an_old_day_folder_is_read() {
        let d = tempfile::tempdir().unwrap();
        let now = SystemTime::UNIX_EPOCH + Duration::from_secs(NOW as u64);
        let line = |used: f64, ts: &str| rollout(Some("codex"), (used, 300, NOW + 600), None).replace("2027-01-15T08:00:00.000Z", ts);
        // Twelve newer day folders with older logs, and a log from December that was written to a minute ago.
        for day in 3..15 {
            touch(&d.path().join(format!("2027/01/{day:02}/rollout-x.jsonl")), &format!("{}\n", line(5.0, "2027-01-02T10:00:00Z")), NOW - 90_000);
        }
        touch(&d.path().join("2026/12/20/rollout-old.jsonl"), &format!("{}\n", line(61.0, "2027-01-15T07:59:00Z")), NOW - 60);
        let r = codex_latest(d.path(), now).unwrap();
        assert_eq!((r.windows[0].used, r.at), (61.0, NOW - 60));
    }

    #[test]
    fn newer_logs_without_limits_do_not_hide_the_reading() {
        let d = tempfile::tempdir().unwrap();
        let now = SystemTime::UNIX_EPOCH + Duration::from_secs(NOW as u64);
        let line = rollout(Some("codex"), (33.0, 300, NOW + 600), None);
        touch(&d.path().join("2027/01/15/rollout-real.jsonl"), &format!("{line}\n"), NOW - 3600);
        for i in 0..(CODEX_FILES + 4) {
            touch(&d.path().join(format!("2027/01/15/rollout-empty{i}.jsonl")), "{\"type\":\"session_meta\"}\n", NOW - 10);
        }
        assert_eq!(codex_latest(d.path(), now).map(|r| r.windows[0].used), Some(33.0));
    }

    #[test]
    fn a_models_own_limit_is_kept_apart() {
        let d = tempfile::tempdir().unwrap();
        let now = SystemTime::UNIX_EPOCH + Duration::from_secs(NOW as u64);
        let own = |id: &str, used: f64, ts: &str| rollout(Some(id), (used, 300, NOW + 600), None).replace("2027-01-15T08:00:00.000Z", ts);
        touch(&d.path().join("2027/01/15/rollout-a.jsonl"), &format!("{}\n{}\n{}\n", own("codex_bengalfox", 10.0, "2027-01-15T07:00:00Z"), own("codex", 30.0, "2027-01-15T07:10:00Z"), own("codex_bengalfox", 44.0, "2027-01-15T07:20:00Z")), NOW - 50);
        touch(&d.path().join("2027/01/14/rollout-b.jsonl"), &format!("{}\n", own("codex_bengalfox", 5.0, "2027-01-14T07:00:00Z")), NOW - 90_000);
        let m = codex_models(d.path(), now);
        assert_eq!(m.len(), 1);
        assert_eq!((m[0].id.as_str(), m[0].windows[0].used, m[0].at), ("codex_bengalfox", 44.0, NOW - 2400));
        assert_eq!(codex_latest(d.path(), now).unwrap().windows[0].used, 30.0, "the account's own is not the model's");
    }
}
