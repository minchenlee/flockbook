//! Append-only JSONL mirror of one OpenCode session (`<cache>/opencode/<sid>.<gen>.jsonl`).

use crate::opencode::db::{Db, DbError};
use serde::{Deserialize, Serialize};
use std::path::{Path, PathBuf};

pub const MAX_TEXT_BYTES: usize = 256 * 1024;
pub const MAX_OPEN_CALLS: usize = 200;
pub const MAX_LATE_CALLS: usize = 200;
pub const DEFAULT_PAGE_SIZE: usize = 300;
pub const MAX_PAGES_PER_CALL: usize = 20;
pub const PRUNE_AGE_MS: i64 = 14 * 86_400 * 1000;

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct OpenCall {
    pub message_id: String,
    pub ordinal: i64,
    pub call_id: String,
}

#[derive(Debug, Clone, PartialEq, Eq, Default, Serialize, Deserialize)]
pub struct BuildProgress {
    pub gen: u64,
    pub next_seq: i64,
    pub page_size: usize,
    pub last_seq: i64,
    pub last_ord: i64,
    pub last_msg_done: bool,
    pub open: Vec<OpenCall>,
    pub late: Vec<OpenCall>,
    pub revert: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Eq, Default, Serialize, Deserialize)]
pub struct State {
    pub gen: u64,
    pub len: u64,
    pub seq: i64,
    pub ord: i64,
    pub msg_done: bool,
    pub open: Vec<OpenCall>,
    pub late: Vec<OpenCall>,
    pub revert: Option<String>,
    pub db: String,
    #[serde(default)]
    pub last_sync_ms: i64,
    #[serde(default)]
    pub building: Option<BuildProgress>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SyncStatus {
    pub path: Option<String>,
    pub note: Option<String>,
    pub hard_error: bool,
    pub entry_path: Option<String>,
}

pub fn mirror_dir(_cache_path: &Path) -> Option<PathBuf> {
    None
}

pub fn parse_mirror_path(_path: &str) -> Option<(PathBuf, String, u64)> {
    None
}

pub fn intended_path(dir: &Path, sid: &str, gen: u64) -> String {
    dir.join(format!("{sid}.{gen}.jsonl")).to_string_lossy().into_owned()
}

pub fn in_progress(_dir: &Path, _sid: &str) -> bool {
    false
}

pub fn mark_picked(dir: &Path, sid: &str, _db_path: &Path) -> String {
    intended_path(dir, sid, 1)
}

pub fn sync(sid: &str, db_path: &Path, dir: &Path, db: &dyn Db, now_ms: i64) -> SyncStatus {
    sync_with_page_size(sid, db_path, dir, db, now_ms, DEFAULT_PAGE_SIZE)
}

pub fn sync_with_page_size(
    _sid: &str,
    _db_path: &Path,
    _dir: &Path,
    _db: &dyn Db,
    _now_ms: i64,
    _page_size: usize,
) -> SyncStatus {
    SyncStatus {
        path: None,
        note: Some("stub".into()),
        hard_error: true,
        entry_path: None,
    }
}

pub fn refresh(
    _entry_path: &str,
    _cache_path: Option<&Path>,
    _make_db: &dyn Fn(&Path) -> Result<Box<dyn Db>, DbError>,
    _now_ms: i64,
) -> SyncStatus {
    SyncStatus {
        path: None,
        note: Some("stub".into()),
        hard_error: true,
        entry_path: None,
    }
}

pub fn prune_old(_dir: &Path, _keep_sid: Option<&str>, _now_ms: i64) {}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::opencode::db::{MessageRow, PartRow, SessionRow, SqliteCliDb};
    use herdr_core::{ConversationParser, ItemKind};
    use std::sync::atomic::{AtomicUsize, Ordering};
    use std::sync::{Arc, Mutex};

    #[derive(Clone, Default)]
    struct MockData {
        sessions: Vec<SessionRow>,
        messages: Vec<MessageRow>,
        parts: Vec<PartRow>,
        fail_with: Option<DbError>,
        cap_above_limit: Option<usize>,
        delay_ms: u64,
    }

    struct MockDb {
        data: Arc<Mutex<MockData>>,
        queries: Arc<AtomicUsize>,
    }

    impl MockDb {
        fn new(data: MockData) -> (Self, Arc<Mutex<MockData>>, Arc<AtomicUsize>) {
            let shared = Arc::new(Mutex::new(data));
            let count = Arc::new(AtomicUsize::new(0));
            (
                Self {
                    data: Arc::clone(&shared),
                    queries: Arc::clone(&count),
                },
                shared,
                count,
            )
        }
    }

    impl Db for MockDb {
        fn sessions(&self) -> Result<Vec<SessionRow>, DbError> {
            self.queries.fetch_add(1, Ordering::Relaxed);
            let d = self.data.lock().unwrap();
            if let Some(e) = &d.fail_with {
                return Err(e.clone());
            }
            Ok(d.sessions.clone())
        }

        fn session(&self, sid: &str) -> Result<Option<SessionRow>, DbError> {
            self.queries.fetch_add(1, Ordering::Relaxed);
            let delay = self.data.lock().unwrap().delay_ms;
            if delay > 0 {
                std::thread::sleep(std::time::Duration::from_millis(delay));
            }
            let d = self.data.lock().unwrap();
            if let Some(e) = &d.fail_with {
                return Err(e.clone());
            }
            Ok(d.sessions.iter().find(|s| s.id == sid).cloned())
        }

        fn message_seq(&self, _sid: &str, msg_id: &str) -> Result<Option<i64>, DbError> {
            self.queries.fetch_add(1, Ordering::Relaxed);
            let d = self.data.lock().unwrap();
            if let Some(e) = &d.fail_with {
                return Err(e.clone());
            }
            Ok(d.messages.iter().find(|m| m.id == msg_id).map(|m| m.seq))
        }

        fn messages_from(&self, _sid: &str, min_seq: i64, limit: usize) -> Result<Vec<MessageRow>, DbError> {
            self.queries.fetch_add(1, Ordering::Relaxed);
            let d = self.data.lock().unwrap();
            if let Some(e) = &d.fail_with {
                return Err(e.clone());
            }
            if let Some(cap) = d.cap_above_limit {
                if limit > cap {
                    return Err(DbError::CapExceeded);
                }
            }
            let mut out: Vec<MessageRow> = d
                .messages
                .iter()
                .filter(|m| m.seq >= min_seq)
                .cloned()
                .collect();
            out.sort_by_key(|m| m.seq);
            out.truncate(limit);
            Ok(out)
        }

        fn parts_in_seq_range(&self, _sid: &str, lo_seq: i64, hi_seq: i64) -> Result<Vec<PartRow>, DbError> {
            self.queries.fetch_add(1, Ordering::Relaxed);
            let d = self.data.lock().unwrap();
            if let Some(e) = &d.fail_with {
                return Err(e.clone());
            }
            let mut seq_by_msg = std::collections::HashMap::new();
            for m in &d.messages {
                if m.seq >= lo_seq && m.seq <= hi_seq {
                    seq_by_msg.insert(m.id.as_str(), m.seq);
                }
            }
            let mut out: Vec<PartRow> = d
                .parts
                .iter()
                .filter(|p| seq_by_msg.contains_key(p.message_id.as_str()))
                .cloned()
                .collect();
            out.sort_by_key(|p| (seq_by_msg[p.message_id.as_str()], p.ordinal));
            Ok(out)
        }

        fn parts_by_keys(&self, keys: &[(String, i64)]) -> Result<Vec<PartRow>, DbError> {
            self.queries.fetch_add(1, Ordering::Relaxed);
            let d = self.data.lock().unwrap();
            if let Some(e) = &d.fail_with {
                return Err(e.clone());
            }
            Ok(d.parts
                .iter()
                .filter(|p| keys.iter().any(|(m, o)| m == &p.message_id && *o == p.ordinal))
                .cloned()
                .collect())
        }
    }

    fn base_session(id: &str) -> SessionRow {
        SessionRow {
            id: id.into(),
            parent_id: None,
            directory: "/w/repo".into(),
            time_created: 1000,
            time_updated: 1000,
            time_archived: None,
            time_busy: Some(1000),
            time_idle: Some(1500),
            revert: None,
        }
    }

    fn user_msg(id: &str, seq: i64, ts: i64, text: &str) -> MessageRow {
        MessageRow {
            id: id.into(),
            seq,
            time_created: ts,
            time_updated: ts,
            kind: "user".into(),
            text: Some(text.into()),
            files: 0,
            msg_created: Some(ts),
            completed: None,
            provider_id: None,
            model_id: None,
        }
    }

    fn asst_msg(id: &str, seq: i64, ts: i64, completed: Option<i64>) -> MessageRow {
        MessageRow {
            id: id.into(),
            seq,
            time_created: ts,
            time_updated: ts,
            kind: "assistant".into(),
            text: None,
            files: 0,
            msg_created: Some(ts),
            completed,
            provider_id: Some("openai".into()),
            model_id: Some("gpt-5".into()),
        }
    }

    fn text_part(mid: &str, ord: i64, text: &str) -> PartRow {
        PartRow {
            message_id: mid.into(),
            ordinal: ord,
            kind: "text".into(),
            text: Some(text.into()),
            call_id: None,
            tool_name: None,
            status: None,
            input: None,
            output: None,
            time_created: Some(1000),
            time_ran: None,
            time_completed: None,
        }
    }

    fn tool_part(mid: &str, ord: i64, call_id: &str, name: &str, status: &str, input: &str, output: &str) -> PartRow {
        PartRow {
            message_id: mid.into(),
            ordinal: ord,
            kind: "tool".into(),
            text: None,
            call_id: Some(call_id.into()),
            tool_name: Some(name.into()),
            status: Some(status.into()),
            input: Some(input.into()),
            output: Some(output.into()),
            time_created: Some(1000),
            time_ran: Some(1100),
            time_completed: if status == "completed" || status == "error" { Some(1200) } else { None },
        }
    }

    fn parse_mirror(path: &str) -> Vec<herdr_core::ConversationItem> {
        let raw = std::fs::read_to_string(path).unwrap();
        let mut p = ConversationParser::new();
        for l in raw.lines().filter(|l| !l.is_empty()) {
            p.feed(l);
        }
        p.items()
    }

    #[test]
    fn unfinished_assistant_then_user_then_reply() {
        let dir = tempfile::tempdir().unwrap();
        let db_file = dir.path().join("oc.db");
        let mdir = dir.path().join("opencode");
        let (db, shared, _) = MockDb::new(MockData {
            sessions: vec![base_session("ses_1")],
            messages: vec![
                user_msg("msg_1", 10, 1000, "hi"),
                asst_msg("msg_2", 20, 2000, None),
            ],
            parts: vec![text_part("msg_2", 0, "draft reply")],
            ..Default::default()
        });
        let s1 = sync("ses_1", &db_file, &mdir, &db, 5000);
        let p1 = s1.path.unwrap();
        let items1 = parse_mirror(&p1);
        assert_eq!(items1.len(), 1, "unfinished assistant text held back: {items1:?}");
        assert!(matches!(&items1[0].kind, ItemKind::UserText(t) if t == "hi"));

        {
            let mut d = shared.lock().unwrap();
            d.messages.push(user_msg("msg_3", 30, 3000, "next"));
            d.messages.push(asst_msg("msg_4", 40, 4000, Some(4500)));
            d.parts.push(text_part("msg_4", 0, "done"));
        }
        let s2 = sync("ses_1", &db_file, &mdir, &db, 7000);
        assert_eq!(s2.path.as_deref(), Some(p1.as_str()));
        let items2 = parse_mirror(&p1);
        assert_eq!(items2.len(), 4);
        assert!(matches!(&items2[1].kind, ItemKind::AssistantText(t) if t == "draft reply"));
        assert!(matches!(&items2[2].kind, ItemKind::UserText(t) if t == "next"));
        assert!(matches!(&items2[3].kind, ItemKind::AssistantText(t) if t == "done"));
    }

    #[test]
    fn busy_turn_over_600s_not_interrupted_until_idle_or_6h() {
        let dir = tempfile::tempdir().unwrap();
        let db_file = dir.path().join("oc.db");
        let mdir = dir.path().join("opencode");
        let mut sess = base_session("ses_1");
        sess.time_busy = Some(5000);
        sess.time_idle = Some(4000); // busy!
        let (db, shared, _) = MockDb::new(MockData {
            sessions: vec![sess],
            messages: vec![asst_msg("msg_1", 10, 2000, None)],
            parts: vec![tool_part("msg_1", 0, "c1", "bash", "running", "{\"command\":\"sleep 900\"}", "")],
            ..Default::default()
        });
        // 700 s later, still busy: NOT interrupted.
        let s1 = sync("ses_1", &db_file, &mdir, &db, 2000 + 700_000);
        let items1 = parse_mirror(s1.path.as_deref().unwrap());
        assert!(items1.iter().any(|i| matches!(i.kind, ItemKind::PermissionRequest(_))), "still running/open: {items1:?}");

        // Over 6 hours later even while busy -> interrupted.
        let s2 = sync("ses_1", &db_file, &mdir, &db, 2000 + 6 * 3_600_000 + 1000);
        let items2 = parse_mirror(s2.path.as_deref().unwrap());
        assert!(items2.iter().any(|i| matches!(&i.kind, ItemKind::ToolChips(c) if c[0].calls[0].output.as_deref() == Some("interrupted") && c[0].calls[0].is_error)));

        // Later the real result arrives (`late` list)!
        shared.lock().unwrap().parts[0] = tool_part("msg_1", 0, "c1", "bash", "completed", "{\"command\":\"sleep 900\"}", "finished ok");
        let s3 = sync("ses_1", &db_file, &mdir, &db, 2000 + 6 * 3_600_000 + 3000);
        let items3 = parse_mirror(s3.path.as_deref().unwrap());
        assert!(items3.iter().any(|i| matches!(&i.kind, ItemKind::ToolChips(c) if c[0].calls[0].output.as_deref() == Some("finished ok") && !c[0].calls[0].is_error)));
    }

    #[test]
    fn streaming_and_pending_tool_parts_held_back_until_running() {
        let dir = tempfile::tempdir().unwrap();
        let db_file = dir.path().join("oc.db");
        let mdir = dir.path().join("opencode");
        let (db, shared, _) = MockDb::new(MockData {
            sessions: vec![base_session("ses_1")],
            messages: vec![asst_msg("msg_1", 10, 1000, None)],
            parts: vec![tool_part("msg_1", 0, "c1", "bash", "streaming", "", "")],
            ..Default::default()
        });
        let s1 = sync("ses_1", &db_file, &mdir, &db, 2000);
        let p = s1.path.unwrap();
        assert!(parse_mirror(&p).is_empty(), "streaming tool part must be held back");

        shared.lock().unwrap().parts[0] = tool_part("msg_1", 0, "c1", "bash", "running", "{\"command\":\"ls\"}", "");
        let _ = sync("ses_1", &db_file, &mdir, &db, 4000);
        let items2 = parse_mirror(&p);
        assert_eq!(items2.len(), 1);
        assert!(matches!(&items2[0].kind, ItemKind::PermissionRequest(r) if r.command == "ls"));
    }

    #[test]
    fn length_mismatch_starts_new_generation_without_truncating() {
        let dir = tempfile::tempdir().unwrap();
        let db_file = dir.path().join("oc.db");
        let mdir = dir.path().join("opencode");
        let (db, _, _) = MockDb::new(MockData {
            sessions: vec![base_session("ses_1")],
            messages: vec![user_msg("msg_1", 10, 1000, "hello")],
            ..Default::default()
        });
        let s1 = sync("ses_1", &db_file, &mdir, &db, 2000);
        let p1 = s1.path.unwrap();
        assert!(p1.ends_with("ses_1.1.jsonl"));
        // Simulate crash between append and state write: append junk to gen 1.
        let mut bytes = std::fs::read(&p1).unwrap();
        bytes.extend_from_slice(b"{\"partial\":");
        std::fs::write(&p1, &bytes).unwrap();

        let s2 = sync("ses_1", &db_file, &mdir, &db, 4000);
        let p2 = s2.path.unwrap();
        assert!(p2.ends_with("ses_1.2.jsonl"), "expected gen 2, got {p2}");
        // Gen 1 was NOT truncated.
        assert_eq!(std::fs::read(&p1).unwrap().len(), bytes.len());
        assert_eq!(parse_mirror(&p2).len(), 1);
    }

    #[test]
    fn revert_set_then_cleared_produces_new_generations_with_exclusion() {
        let dir = tempfile::tempdir().unwrap();
        let db_file = dir.path().join("oc.db");
        let mdir = dir.path().join("opencode");
        let (db, shared, _) = MockDb::new(MockData {
            sessions: vec![base_session("ses_1")],
            messages: vec![
                user_msg("msg_1", 10, 1000, "first"),
                user_msg("msg_2", 20, 2000, "reverted"),
                user_msg("msg_3", 30, 3000, "after"),
            ],
            ..Default::default()
        });
        let s1 = sync("ses_1", &db_file, &mdir, &db, 2000);
        assert!(s1.path.as_deref().unwrap().ends_with("ses_1.1.jsonl"));
        assert_eq!(parse_mirror(s1.path.as_deref().unwrap()).len(), 3);

        shared.lock().unwrap().sessions[0].revert = Some(r#"{"messageID":"msg_2"}"#.into());
        let s2 = sync("ses_1", &db_file, &mdir, &db, 4000);
        let p2 = s2.path.unwrap();
        assert!(p2.ends_with("ses_1.2.jsonl"));
        let items2 = parse_mirror(&p2);
        assert_eq!(items2.len(), 1);
        assert!(matches!(&items2[0].kind, ItemKind::UserText(t) if t == "first"));

        shared.lock().unwrap().sessions[0].revert = None;
        let s3 = sync("ses_1", &db_file, &mdir, &db, 6000);
        let p3 = s3.path.unwrap();
        assert!(p3.ends_with("ses_1.3.jsonl"));
        assert_eq!(parse_mirror(&p3).len(), 3);
        // Gen 1 deleted; only gen 2 (previous) and gen 3 (current) kept.
        assert!(!mdir.join("ses_1.1.jsonl").exists());
        assert!(mdir.join("ses_1.2.jsonl").exists());
        assert!(mdir.join("ses_1.3.jsonl").exists());
    }

    #[test]
    fn concurrent_sync_waits_on_lock_and_sees_new_generation() {
        let dir = tempfile::tempdir().unwrap();
        let db_file = dir.path().join("oc.db");
        let mdir = dir.path().join("opencode");
        let (db1, shared, _) = MockDb::new(MockData {
            sessions: vec![base_session("ses_1")],
            messages: vec![user_msg("msg_1", 10, 1000, "one")],
            ..Default::default()
        });
        let s1 = sync("ses_1", &db_file, &mdir, &db1, 2000);
        let p1 = s1.path.unwrap();
        let old_len = std::fs::read(&p1).unwrap().len();

        // Trigger a new generation (revert changed) with a short delay in thread 1.
        {
            let mut d = shared.lock().unwrap();
            d.sessions[0].revert = Some(r#"{"messageID":"msg_99"}"#.into());
            d.messages.push(user_msg("msg_2", 20, 2000, "two"));
            d.delay_ms = 150;
        }
        let db2 = MockDb {
            data: Arc::clone(&shared),
            queries: Arc::new(AtomicUsize::new(0)),
        };
        let d1 = db_file.clone();
        let m1 = mdir.clone();
        let h1 = std::thread::spawn(move || sync("ses_1", &d1, &m1, &db1, 4000));
        std::thread::sleep(std::time::Duration::from_millis(30));
        let s_second = sync("ses_1", &db_file, &mdir, &db2, 5000);
        let s_first = h1.join().unwrap();
        assert!(s_first.path.as_deref().unwrap().ends_with("ses_1.2.jsonl"));
        assert_eq!(s_second.path, s_first.path);
        // Old gen 1 file was never appended to.
        assert_eq!(std::fs::read(&p1).unwrap().len(), old_len);
    }

    #[test]
    fn loading_reports_previous_path_or_note_and_resumes_20_page_bound() {
        let dir = tempfile::tempdir().unwrap();
        let db_file = dir.path().join("oc.db");
        let mdir = dir.path().join("opencode");
        let msgs: Vec<MessageRow> = (1..=45)
            .map(|i| user_msg(&format!("msg_{i}"), i * 10, 1000 + i, &format!("m{i}")))
            .collect();
        let (db, shared, _) = MockDb::new(MockData {
            sessions: vec![base_session("ses_1")],
            messages: msgs,
            ..Default::default()
        });
        // page_size 2 -> 20 pages = 40 messages on call 1 -> loading!
        let s1 = sync_with_page_size("ses_1", &db_file, &mdir, &db, 2000, 2);
        assert_eq!(s1.path, None);
        assert_eq!(s1.note.as_deref(), Some("reading this chat…"));
        assert!(!s1.hard_error);
        assert_eq!(s1.entry_path.as_deref(), Some(mdir.join("ses_1.1.jsonl").to_str().unwrap()));
        assert!(in_progress(&mdir, "ses_1"));

        // Call 2 finishes remaining 5 messages.
        let s2 = sync_with_page_size("ses_1", &db_file, &mdir, &db, 2100, 2);
        let p1 = s2.path.unwrap();
        assert!(p1.ends_with("ses_1.1.jsonl"));
        assert_eq!(s2.note, None);
        assert_eq!(parse_mirror(&p1).len(), 45);

        // Now trigger rebuild (gen 2) with 45 messages: while loading gen 2, returns previous gen 1 path!
        shared.lock().unwrap().sessions[0].revert = Some(r#"{"messageID":"msg_none"}"#.into());
        let s3 = sync_with_page_size("ses_1", &db_file, &mdir, &db, 4000, 2);
        assert_eq!(s3.path.as_deref(), Some(p1.as_str()));
        assert_eq!(s3.note, None);
        assert_eq!(s3.entry_path.as_deref(), Some(mdir.join("ses_1.2.jsonl").to_str().unwrap()));

        let s4 = sync_with_page_size("ses_1", &db_file, &mdir, &db, 4100, 2);
        let p2 = s4.path.unwrap();
        assert!(p2.ends_with("ses_1.2.jsonl"));
        assert_eq!(parse_mirror(&p2).len(), 45);
    }

    #[test]
    fn cap_exceeded_halves_page_size_and_256kb_text_is_cut() {
        let dir = tempfile::tempdir().unwrap();
        let db_file = dir.path().join("oc.db");
        let mdir = dir.path().join("opencode");
        let huge = "x".repeat(300_000);
        let (db, _, _) = MockDb::new(MockData {
            sessions: vec![base_session("ses_1")],
            messages: vec![
                user_msg("msg_1", 10, 1000, &huge),
                user_msg("msg_2", 20, 2000, "small"),
            ],
            cap_above_limit: Some(2),
            ..Default::default()
        });
        let s1 = sync_with_page_size("ses_1", &db_file, &mdir, &db, 3000, 8);
        let p = s1.path.unwrap();
        let raw = std::fs::read_to_string(&p).unwrap();
        assert!(raw.contains("…[cut]"), "text over 256 KB must be cut with marker");
        assert_eq!(parse_mirror(&p).len(), 2);
    }

    #[test]
    fn open_and_late_caps_at_200_and_seq_gaps() {
        let dir = tempfile::tempdir().unwrap();
        let db_file = dir.path().join("oc.db");
        let mdir = dir.path().join("opencode");
        let mut parts = Vec::new();
        for i in 0..205 {
            parts.push(tool_part(
                "msg_2",
                i,
                &format!("call_{i}"),
                "bash",
                "running",
                "{\"command\":\"echo\"}",
                "",
            ));
        }
        let (db, shared, _) = MockDb::new(MockData {
            sessions: vec![base_session("ses_1")],
            messages: vec![
                user_msg("msg_1", 7, 1000, "start"),
                asst_msg("msg_2", 99, 2000, None),
            ],
            parts,
            ..Default::default()
        });
        let s1 = sync("ses_1", &db_file, &mdir, &db, 3000);
        let p = s1.path.unwrap();
        let state: State = serde_json::from_slice(&std::fs::read(mdir.join("ses_1.state")).unwrap()).unwrap();
        assert_eq!(state.open.len(), 200);
        assert_eq!(state.late.len(), 5);
        assert_eq!(state.seq, 99);

        // Now finish msg_2 and add 210 more open calls on msg_3 that also finishes -> late capped at 200.
        {
            let mut d = shared.lock().unwrap();
            d.messages[1].completed = Some(2500);
            d.messages.push(asst_msg("msg_3", 250, 3000, Some(3500)));
            for i in 0..20 {
                d.parts.push(tool_part(
                    "msg_3",
                    i,
                    &format!("call_b_{i}"),
                    "bash",
                    "running",
                    "{\"command\":\"echo\"}",
                    "",
                ));
            }
        }
        let _ = sync("ses_1", &db_file, &mdir, &db, 5000);
        let state2: State = serde_json::from_slice(&std::fs::read(mdir.join("ses_1.state")).unwrap()).unwrap();
        assert_eq!(state2.open.len(), 0);
        assert_eq!(state2.late.len(), 200);
        // Deleting message at state.seq triggers new generation!
        shared.lock().unwrap().messages.retain(|m| m.seq != 250);
        let s3 = sync("ses_1", &db_file, &mdir, &db, 7000);
        assert!(s3.path.unwrap().ends_with("ses_1.2.jsonl"));
    }

    #[test]
    fn rate_limit_and_prune_14_days() {
        let dir = tempfile::tempdir().unwrap();
        let db_file = dir.path().join("oc.db");
        let mdir = dir.path().join("opencode");
        let (db, _, queries) = MockDb::new(MockData {
            sessions: vec![base_session("ses_1")],
            messages: vec![user_msg("msg_1", 10, 1000, "hi")],
            ..Default::default()
        });
        let _ = sync("ses_1", &db_file, &mdir, &db, 10_000);
        let q1 = queries.load(Ordering::Relaxed);
        // Within 1 second: rate limited, no DB queries.
        let _ = sync("ses_1", &db_file, &mdir, &db, 10_500);
        assert_eq!(queries.load(Ordering::Relaxed), q1);
        // After 1 second: queries DB again.
        let _ = sync("ses_1", &db_file, &mdir, &db, 11_000);
        assert!(queries.load(Ordering::Relaxed) > q1);

        // Prune: create stale session files and unrelated file.
        std::fs::write(mdir.join("ses_old1.1.jsonl"), "x").unwrap();
        std::fs::write(mdir.join("ses_old1.2.jsonl.tmp"), "x").unwrap();
        std::fs::write(mdir.join("ses_old1.state"), "{}").unwrap();
        std::fs::write(mdir.join("ses_old1.lock"), "").unwrap();
        std::fs::write(mdir.join("keep_unrelated.txt"), "ok").unwrap();
        let old_time = std::time::UNIX_EPOCH + std::time::Duration::from_secs(100);
        for name in ["ses_old1.1.jsonl", "ses_old1.2.jsonl.tmp", "ses_old1.state", "ses_old1.lock"] {
            std::fs::File::options().write(true).open(mdir.join(name)).unwrap().set_modified(old_time).unwrap();
        }
        prune_old(&mdir, Some("ses_1"), 20 * 86_400 * 1000);
        assert!(!mdir.join("ses_old1.1.jsonl").exists());
        assert!(!mdir.join("ses_old1.2.jsonl.tmp").exists());
        assert!(!mdir.join("ses_old1.state").exists());
        assert!(!mdir.join("ses_old1.lock").exists());
        assert!(mdir.join("ses_1.1.jsonl").exists());
        assert!(mdir.join("keep_unrelated.txt").exists());
    }

    #[cfg(unix)]
    #[test]
    fn real_sqlite3_db_bytes_and_mtime_unchanged_after_syncs() {
        let sqlite = crate::opencode::db::find_sqlite3().expect("sqlite3 must exist on unix");
        let dir = tempfile::tempdir().unwrap();
        let db_file = dir.path().join("opencode.db");
        let mdir = dir.path().join("opencode");
        let schema = r#"
            CREATE TABLE session_v2 (id TEXT PRIMARY KEY, parent_id TEXT, directory TEXT NOT NULL, time_created INTEGER NOT NULL, time_updated INTEGER NOT NULL, time_archived INTEGER, time_busy INTEGER, time_idle INTEGER, revert TEXT);
            CREATE TABLE session_message (id TEXT PRIMARY KEY, session_id TEXT NOT NULL, seq INTEGER NOT NULL, time_created INTEGER NOT NULL, time_updated INTEGER NOT NULL, data TEXT NOT NULL);
            CREATE TABLE session_part (message_id TEXT NOT NULL, ordinal INTEGER NOT NULL, data TEXT NOT NULL, PRIMARY KEY (message_id, ordinal));
            INSERT INTO session_v2 VALUES ('ses_real1', NULL, '/w/r', 1000, 3000, NULL, 2000, 3000, NULL);
            INSERT INTO session_message VALUES ('msg_1', 'ses_real1', 10, 1000, 1000, '{"type":"user","time":1000,"text":"hello"}');
            INSERT INTO session_message VALUES ('msg_2', 'ses_real1', 20, 2000, 3000, '{"type":"assistant","time":{"created":2000,"completed":3000},"model":{"providerID":"anthropic","id":"claude-opus-4"}}');
            INSERT INTO session_part VALUES ('msg_2', 0, '{"type":"text","text":"world"}');
        "#;
        let out = std::process::Command::new(sqlite)
            .args(["-init", "/dev/null", "-batch", "-bail"])
            .arg(&db_file)
            .stdin(std::process::Stdio::piped())
            .stdout(std::process::Stdio::piped())
            .stderr(std::process::Stdio::piped())
            .spawn()
            .and_then(|mut c| {
                use std::io::Write;
                if let Some(mut s) = c.stdin.take() {
                    s.write_all(schema.as_bytes())?;
                }
                c.wait_with_output()
            })
            .unwrap();
        assert!(out.status.success());

        let before_bytes = std::fs::read(&db_file).unwrap();
        let before_mtime = std::fs::metadata(&db_file).unwrap().modified().unwrap();

        let db = SqliteCliDb::new(db_file.clone());
        let s1 = sync("ses_real1", &db_file, &mdir, &db, 5000);
        let p = s1.path.unwrap();
        assert_eq!(parse_mirror(&p).len(), 2);

        let after_bytes = std::fs::read(&db_file).unwrap();
        let after_mtime = std::fs::metadata(&db_file).unwrap().modified().unwrap();
        assert_eq!(before_bytes, after_bytes);
        assert_eq!(before_mtime, after_mtime);
    }
}
