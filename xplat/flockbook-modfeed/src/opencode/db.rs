//! Read-only OpenCode SQLite queries through the system `sqlite3` CLI (unix only; no new crate).
//!
//! Binary lookup checks `/usr/bin/sqlite3`, then `/opt/homebrew/bin/sqlite3` and `/usr/local/bin/sqlite3`
//! (the Homebrew paths are user-writable on macOS, documented in `protocol.md`).

use serde::Deserialize;
use std::ffi::OsString;
use std::path::{Path, PathBuf};

pub const SQLITE3_CANDIDATES: [&str; 3] = [
    "/usr/bin/sqlite3",
    "/opt/homebrew/bin/sqlite3",
    "/usr/local/bin/sqlite3",
];

pub const MAX_STDOUT: usize = 32 * 1024 * 1024;
pub const TIMEOUT_SECS: u64 = 10;

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum DbError {
    NotSupported,
    NotFound,
    OpenFailed(String),
    CapExceeded,
}

impl DbError {
    pub fn note(&self) -> &'static str {
        match self {
            DbError::NotSupported => "OpenCode is not supported on this OS yet",
            DbError::NotFound => "sqlite3 was not found",
            DbError::OpenFailed(_) | DbError::CapExceeded => "cannot open OpenCode's database",
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Deserialize)]
pub struct SessionRow {
    pub id: String,
    #[serde(default)]
    pub parent_id: Option<String>,
    #[serde(default)]
    pub directory: String,
    #[serde(default)]
    pub time_created: i64,
    #[serde(default)]
    pub time_updated: i64,
    #[serde(default)]
    pub time_archived: Option<i64>,
    #[serde(default)]
    pub time_busy: Option<i64>,
    #[serde(default)]
    pub time_idle: Option<i64>,
    #[serde(default)]
    pub revert: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Eq, Deserialize)]
pub struct MessageRow {
    pub id: String,
    pub seq: i64,
    #[serde(default)]
    pub time_created: i64,
    #[serde(default)]
    pub time_updated: i64,
    #[serde(default)]
    pub kind: String,
    #[serde(default)]
    pub text: Option<String>,
    #[serde(default)]
    pub files: i64,
    #[serde(default)]
    pub msg_created: Option<i64>,
    #[serde(default)]
    pub completed: Option<i64>,
    #[serde(default)]
    pub provider_id: Option<String>,
    #[serde(default)]
    pub model_id: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Eq, Deserialize)]
pub struct PartRow {
    pub message_id: String,
    pub ordinal: i64,
    #[serde(default)]
    pub kind: String,
    #[serde(default)]
    pub text: Option<String>,
    #[serde(default)]
    pub call_id: Option<String>,
    #[serde(default)]
    pub tool_name: Option<String>,
    #[serde(default)]
    pub status: Option<String>,
    #[serde(default)]
    pub input: Option<String>,
    #[serde(default)]
    pub output: Option<String>,
    #[serde(default)]
    pub time_created: Option<i64>,
    #[serde(default)]
    pub time_ran: Option<i64>,
    #[serde(default)]
    pub time_completed: Option<i64>,
}

pub trait Db: Send + Sync {
    fn sessions(&self) -> Result<Vec<SessionRow>, DbError>;
    fn session(&self, sid: &str) -> Result<Option<SessionRow>, DbError>;
    fn message_seq(&self, sid: &str, msg_id: &str) -> Result<Option<i64>, DbError>;
    fn messages_from(&self, sid: &str, min_seq: i64, limit: usize) -> Result<Vec<MessageRow>, DbError>;
    fn parts_in_seq_range(&self, sid: &str, lo_seq: i64, hi_seq: i64) -> Result<Vec<PartRow>, DbError>;
    fn parts_by_keys(&self, keys: &[(String, i64)]) -> Result<Vec<PartRow>, DbError>;
}

pub fn valid_sql_id(_id: &str) -> bool {
    false
}

pub fn db_path(_agent_env: &str, _home: &str) -> PathBuf {
    PathBuf::new()
}

pub fn find_sqlite3() -> Option<&'static Path> {
    None
}

pub fn sqlite3_args(_db_path: &Path) -> Vec<OsString> {
    Vec::new()
}

pub fn parse_json_rows<T: for<'de> Deserialize<'de>>(_bytes: &[u8]) -> Result<Vec<T>, DbError> {
    Err(DbError::OpenFailed("stub".into()))
}

pub struct SqliteCliDb {
    pub db_path: PathBuf,
}

impl SqliteCliDb {
    pub fn new(db_path: PathBuf) -> Self {
        Self { db_path }
    }
}

impl Db for SqliteCliDb {
    fn sessions(&self) -> Result<Vec<SessionRow>, DbError> {
        Err(DbError::OpenFailed("stub".into()))
    }
    fn session(&self, _sid: &str) -> Result<Option<SessionRow>, DbError> {
        Err(DbError::OpenFailed("stub".into()))
    }
    fn message_seq(&self, _sid: &str, _msg_id: &str) -> Result<Option<i64>, DbError> {
        Err(DbError::OpenFailed("stub".into()))
    }
    fn messages_from(&self, _sid: &str, _min_seq: i64, _limit: usize) -> Result<Vec<MessageRow>, DbError> {
        Err(DbError::OpenFailed("stub".into()))
    }
    fn parts_in_seq_range(&self, _sid: &str, _lo_seq: i64, _hi_seq: i64) -> Result<Vec<PartRow>, DbError> {
        Err(DbError::OpenFailed("stub".into()))
    }
    fn parts_by_keys(&self, _keys: &[(String, i64)]) -> Result<Vec<PartRow>, DbError> {
        Err(DbError::OpenFailed("stub".into()))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn db_path_respects_xdg_last_match_and_default() {
        assert_eq!(
            db_path("opencode --flag XDG_DATA_HOME=/fake XDG_DATA_HOME=/data/xdg/", "/Users/alice"),
            PathBuf::from("/data/xdg/opencode/opencode.db")
        );
        assert_eq!(
            db_path("opencode HOME=/Users/alice", "/Users/alice"),
            PathBuf::from("/Users/alice/.local/share/opencode/opencode.db")
        );
        assert_eq!(
            db_path("opencode XDG_DATA_HOME=/old XDG_DATA_HOME= OTHER=1", "/home/bob"),
            PathBuf::from("/home/bob/.local/share/opencode/opencode.db")
        );
    }

    #[test]
    fn sql_id_validation_allows_safe_ids_and_blocks_injection() {
        assert!(valid_sql_id("ses_01ABCxyz"));
        assert!(valid_sql_id("msg_99-a_b"));
        assert!(valid_sql_id("prt_1234"));
        assert!(valid_sql_id("call_xyz"));
        assert!(valid_sql_id(&"a".repeat(64)));
        assert!(!valid_sql_id(""));
        assert!(!valid_sql_id(&"a".repeat(65)));
        assert!(!valid_sql_id("ses_1' OR 1=1--"));
        assert!(!valid_sql_id("functions.bash:0"));
        assert!(!valid_sql_id("ses_1;DROP TABLE session_v2"));
    }

    #[test]
    fn sqlite3_argv_contains_required_hardening_flags() {
        let args: Vec<String> = sqlite3_args(Path::new("/tmp/oc.db"))
            .into_iter()
            .map(|s| s.to_string_lossy().into_owned())
            .collect();
        assert!(args.windows(2).any(|w| w == ["-init", "/dev/null"]), "args: {args:?}");
        assert!(args.contains(&"-batch".into()), "args: {args:?}");
        assert!(args.contains(&"-bail".into()), "args: {args:?}");
        assert!(args.contains(&"-safe".into()), "args: {args:?}");
        assert!(args.contains(&"-readonly".into()), "args: {args:?}");
        assert!(args.contains(&"-json".into()), "args: {args:?}");
        assert_eq!(args.last().map(String::as_str), Some("/tmp/oc.db"));
    }

    #[test]
    fn canned_json_parsing_handles_empty_valid_and_bad_json() {
        let empty: Vec<SessionRow> = parse_json_rows(b"  \n ").unwrap();
        assert!(empty.is_empty());

        assert!(matches!(parse_json_rows::<SessionRow>(b"not json"), Err(DbError::OpenFailed(_))));

        let sessions_json = br#"[
            {"id":"ses_1","parent_id":null,"directory":"/w/p","time_created":1000,"time_updated":2000,"time_archived":null,"time_busy":1900,"time_idle":1800,"revert":null},
            {"id":"ses_2","parent_id":"ses_1","directory":"/w/p","time_created":1500,"time_updated":2100,"time_archived":3000,"time_busy":null,"time_idle":null,"revert":"{\"messageID\":\"msg_1\"}"}
        ]"#;
        let rows: Vec<SessionRow> = parse_json_rows(sessions_json).unwrap();
        assert_eq!(rows.len(), 2);
        assert_eq!(rows[0].id, "ses_1");
        assert_eq!(rows[1].parent_id.as_deref(), Some("ses_1"));
        assert_eq!(rows[1].time_archived, Some(3000));

        let msgs_json = br#"[
            {"id":"msg_1","seq":10,"time_created":100,"time_updated":100,"kind":"user","text":"hello","files":2,"msg_created":100,"completed":null,"provider_id":null,"model_id":null},
            {"id":"msg_2","seq":15,"time_created":200,"time_updated":300,"kind":"assistant","text":null,"files":0,"msg_created":200,"completed":300,"provider_id":"anthropic","model_id":"claude-opus-4"}
        ]"#;
        let msgs: Vec<MessageRow> = parse_json_rows(msgs_json).unwrap();
        assert_eq!(msgs.len(), 2);
        assert_eq!(msgs[0].files, 2);
        assert_eq!(msgs[1].provider_id.as_deref(), Some("anthropic"));

        let parts_json = br#"[
            {"message_id":"msg_2","ordinal":0,"kind":"tool","text":null,"call_id":"functions.bash:0","tool_name":"bash","status":"completed","input":"{\"command\":\"ls\"}","output":"a.txt","time_created":210,"time_ran":220,"time_completed":230}
        ]"#;
        let parts: Vec<PartRow> = parse_json_rows(parts_json).unwrap();
        assert_eq!(parts.len(), 1);
        assert_eq!(parts[0].call_id.as_deref(), Some("functions.bash:0"));
    }

    #[cfg(unix)]
    #[test]
    fn real_sqlite3_readonly_and_queries() {
        let sqlite = find_sqlite3().expect("sqlite3 binary MUST exist on unix for this integration test");
        let args: Vec<String> = sqlite3_args(Path::new("/tmp/check.db"))
            .into_iter()
            .map(|s| s.to_string_lossy().into_owned())
            .collect();
        assert!(args.contains(&"-readonly".into()));
        assert!(args.contains(&"-safe".into()));
        assert!(args.windows(2).any(|w| w == ["-init", "/dev/null"]));

        let dir = tempfile::tempdir().unwrap();
        let db_file = dir.path().join("opencode.db");
        let schema = r#"
            CREATE TABLE session_v2 (
                id TEXT PRIMARY KEY,
                parent_id TEXT,
                directory TEXT NOT NULL,
                time_created INTEGER NOT NULL,
                time_updated INTEGER NOT NULL,
                time_archived INTEGER,
                time_busy INTEGER,
                time_idle INTEGER,
                revert TEXT
            );
            CREATE TABLE session_message (
                id TEXT PRIMARY KEY,
                session_id TEXT NOT NULL,
                seq INTEGER NOT NULL,
                time_created INTEGER NOT NULL,
                time_updated INTEGER NOT NULL,
                data TEXT NOT NULL
            );
            CREATE TABLE session_part (
                message_id TEXT NOT NULL,
                ordinal INTEGER NOT NULL,
                data TEXT NOT NULL,
                PRIMARY KEY (message_id, ordinal)
            );
            INSERT INTO session_v2 VALUES ('ses_root', NULL, '/work/repo', 1000, 5000, NULL, 4000, 4500, '{"messageID":"msg_2"}');
            INSERT INTO session_v2 VALUES ('ses_sub', 'ses_root', '/work/repo', 2000, 3000, NULL, NULL, NULL, NULL);
            INSERT INTO session_message VALUES ('msg_1', 'ses_root', 10, 1000, 1000, '{"type":"user","time":1001,"text":"hi","files":["a.rs"]}');
            INSERT INTO session_message VALUES ('msg_2', 'ses_root', 25, 2000, 2500, '{"type":"assistant","time":{"created":2000,"completed":2500},"model":{"providerID":"openai","id":"gpt-5"}}');
            INSERT INTO session_part VALUES ('msg_2', 0, '{"type":"text","text":"Working"}');
            INSERT INTO session_part VALUES ('msg_2', 1, '{"type":"tool","id":"functions.bash:0","name":"bash","state":{"status":"completed","input":{"command":"pwd"},"content":[{"type":"text","text":"/work/repo"}]},"time":{"created":2100,"ran":2150,"completed":2200}}');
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
        assert!(out.status.success(), "seed sqlite3 failed: {}", String::from_utf8_lossy(&out.stderr));

        let before_bytes = std::fs::read(&db_file).unwrap();
        let before_mtime = std::fs::metadata(&db_file).unwrap().modified().unwrap();

        let db = SqliteCliDb::new(db_file.clone());
        let sessions = db.sessions().unwrap();
        assert_eq!(sessions.len(), 2);
        assert_eq!(sessions[0].id, "ses_root");
        assert_eq!(sessions[1].parent_id.as_deref(), Some("ses_root"));

        let one = db.session("ses_root").unwrap().unwrap();
        assert_eq!(one.time_busy, Some(4000));
        assert_eq!(one.time_idle, Some(4500));

        assert_eq!(db.message_seq("ses_root", "msg_2").unwrap(), Some(25));
        assert_eq!(db.message_seq("ses_root", "msg_missing").unwrap(), None);

        let msgs = db.messages_from("ses_root", 10, 10).unwrap();
        assert_eq!(msgs.len(), 2);
        assert_eq!(msgs[0].kind, "user");
        assert_eq!(msgs[0].text.as_deref(), Some("hi"));
        assert_eq!(msgs[0].files, 1);
        assert_eq!(msgs[0].msg_created, Some(1001));
        assert_eq!(msgs[1].kind, "assistant");
        assert_eq!(msgs[1].completed, Some(2500));
        assert_eq!(msgs[1].provider_id.as_deref(), Some("openai"));
        assert_eq!(msgs[1].model_id.as_deref(), Some("gpt-5"));

        let parts = db.parts_in_seq_range("ses_root", 10, 25).unwrap();
        assert_eq!(parts.len(), 2);
        assert_eq!(parts[0].kind, "text");
        assert_eq!(parts[0].text.as_deref(), Some("Working"));
        assert_eq!(parts[1].kind, "tool");
        assert_eq!(parts[1].call_id.as_deref(), Some("functions.bash:0"));
        assert_eq!(parts[1].output.as_deref(), Some("/work/repo"));

        let keyed = db.parts_by_keys(&[("msg_2".into(), 1)]).unwrap();
        assert_eq!(keyed.len(), 1);
        assert_eq!(keyed[0].tool_name.as_deref(), Some("bash"));

        // Injection blocked before spawning sqlite3.
        assert!(matches!(db.session("ses_1' OR 1=1--"), Err(DbError::OpenFailed(_))));
        // Missing DB fails cleanly.
        let missing = SqliteCliDb::new(dir.path().join("nope.db"));
        assert!(matches!(missing.sessions(), Err(DbError::OpenFailed(_))));

        // Prove the DB file bytes and mtime are untouched.
        let after_bytes = std::fs::read(&db_file).unwrap();
        let after_mtime = std::fs::metadata(&db_file).unwrap().modified().unwrap();
        assert_eq!(before_bytes, after_bytes);
        assert_eq!(before_mtime, after_mtime);
    }
}
