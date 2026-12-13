//! Read-only OpenCode SQLite queries through the system `sqlite3` CLI (unix only; no new crate).
//!
//! Binary lookup checks `/usr/bin/sqlite3`, then `/opt/homebrew/bin/sqlite3` and `/usr/local/bin/sqlite3`
//! (the Homebrew paths are user-writable on macOS, documented in `protocol.md`).

use crate::opencode::env_value_last;
use serde::Deserialize;
use std::ffi::OsString;
use std::io::Read;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Arc;
use std::time::{Duration, Instant};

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
    Transient(String),
    OpenFailed(String),
    SessionNotFound,
    CapExceeded,
}

impl DbError {
    pub fn note(&self) -> &'static str {
        match self {
            DbError::NotSupported => "OpenCode is not supported on this OS yet",
            DbError::NotFound => "sqlite3 was not found",
            DbError::SessionNotFound => "cannot find this session in OpenCode's database",
            DbError::Transient(_) | DbError::OpenFailed(_) | DbError::CapExceeded => {
                "cannot open OpenCode's database"
            }
        }
    }

    /// True only for runner-tagged transient failures (timeout, locked/busy DB) and explicit transient
    /// markers used in unit tests; every other DB error is a hard error.
    pub fn is_transient(&self) -> bool {
        match self {
            DbError::Transient(_) => true,
            DbError::OpenFailed(msg) => {
                matches!(
                    msg.as_str(),
                    "sqlite3 timed out" | "database is locked" | "busy"
                )
            }
            _ => false,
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
    #[serde(default)]
    pub status: Option<String>,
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
    fn messages_from(
        &self,
        sid: &str,
        min_seq: i64,
        limit: usize,
    ) -> Result<Vec<MessageRow>, DbError>;
    fn parts_in_seq_range(
        &self,
        sid: &str,
        lo_seq: i64,
        hi_seq: i64,
    ) -> Result<Vec<PartRow>, DbError>;
    fn parts_by_keys(&self, keys: &[(String, i64)]) -> Result<Vec<PartRow>, DbError>;
}

/// Validates IDs interpolated into SQL: `^(ses|msg|prt|call)?[A-Za-z0-9_-]{1,64}$`.
pub fn valid_sql_id(id: &str) -> bool {
    let ok_chars = |s: &str| {
        !s.is_empty()
            && s.len() <= 64
            && s.bytes()
                .all(|b| b.is_ascii_alphanumeric() || b == b'_' || b == b'-')
    };
    if ok_chars(id) {
        return true;
    }
    for p in ["ses", "msg", "prt", "call"] {
        if let Some(rest) = id.strip_prefix(p) {
            if ok_chars(rest) {
                return true;
            }
        }
    }
    false
}

/// Validates a root/picked OpenCode session id: `^ses_[A-Za-z0-9]+$`.
pub fn valid_session_id(id: &str) -> bool {
    id.strip_prefix("ses_")
        .is_some_and(|rest| !rest.is_empty() && rest.bytes().all(|b| b.is_ascii_alphanumeric()))
}

pub fn db_path(agent_env: &str, home: &str) -> PathBuf {
    if let Some(xdg) = env_value_last(agent_env, "XDG_DATA_HOME") {
        if xdg.starts_with('/') {
            let base = if xdg == "/" {
                "/"
            } else {
                xdg.trim_end_matches('/')
            };
            return Path::new(base).join("opencode").join("opencode.db");
        }
    }
    Path::new(home)
        .join(".local")
        .join("share")
        .join("opencode")
        .join("opencode.db")
}

pub fn find_sqlite3() -> Option<&'static Path> {
    #[cfg(unix)]
    {
        SQLITE3_CANDIDATES
            .iter()
            .map(Path::new)
            .find(|p| p.is_file())
    }
    #[cfg(not(unix))]
    {
        None
    }
}

pub fn sqlite3_args(db_path: &Path) -> Vec<OsString> {
    vec![
        OsString::from("-init"),
        OsString::from("/dev/null"),
        OsString::from("-batch"),
        OsString::from("-bail"),
        OsString::from("-safe"),
        OsString::from("-readonly"),
        OsString::from("-json"),
        db_path.as_os_str().to_os_string(),
    ]
}

pub fn parse_json_rows<T: for<'de> Deserialize<'de>>(bytes: &[u8]) -> Result<Vec<T>, DbError> {
    let trimmed = bytes.trim_ascii();
    if trimmed.is_empty() {
        return Ok(Vec::new());
    }
    serde_json::from_slice(trimmed).map_err(|e| DbError::OpenFailed(e.to_string()))
}

fn read_capped<R: Read>(
    reader: R,
    cap: usize,
    capped: &AtomicBool,
) -> Result<Vec<u8>, std::io::Error> {
    let mut buf = Vec::new();
    let mut limited = reader.take(cap as u64 + 1);
    limited.read_to_end(&mut buf)?;
    if buf.len() > cap {
        capped.store(true, Ordering::Relaxed);
        buf.truncate(cap);
    }
    Ok(buf)
}

#[cfg(not(unix))]
fn run_sqlite3(_db_path: &Path, _sql: &str) -> Result<Vec<u8>, DbError> {
    Err(DbError::NotSupported)
}

#[cfg(unix)]
fn run_sqlite3(db_path: &Path, sql: &str) -> Result<Vec<u8>, DbError> {
    use std::io::Write;
    use std::process::{Command, Stdio};

    let bin = find_sqlite3().ok_or(DbError::NotFound)?;
    if !db_path.is_absolute() {
        return Err(DbError::OpenFailed("database path must be absolute".into()));
    }
    if !db_path.exists() {
        return Err(DbError::OpenFailed("database file does not exist".into()));
    }
    let mut child = Command::new(bin)
        .args(sqlite3_args(db_path))
        .env_clear()
        .env("LC_ALL", "C")
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .map_err(|e| DbError::OpenFailed(e.to_string()))?;

    if let Some(mut stdin) = child.stdin.take() {
        let _ = stdin.write_all(sql.as_bytes());
    }

    let stdout = child
        .stdout
        .take()
        .ok_or_else(|| DbError::OpenFailed("no stdout".into()))?;
    let stderr = child
        .stderr
        .take()
        .ok_or_else(|| DbError::OpenFailed("no stderr".into()))?;

    let out_capped = Arc::new(AtomicBool::new(false));
    let err_capped = Arc::new(AtomicBool::new(false));
    let out_flag = Arc::clone(&out_capped);
    let err_flag = Arc::clone(&err_capped);

    let out_thread = std::thread::spawn(move || read_capped(stdout, MAX_STDOUT, &out_flag));
    let err_thread = std::thread::spawn(move || read_capped(stderr, 64 * 1024, &err_flag));

    let deadline = Instant::now() + Duration::from_secs(TIMEOUT_SECS);
    let status = loop {
        if out_capped.load(Ordering::Relaxed) {
            let _ = child.kill();
            let _ = child.wait();
            let _ = out_thread.join();
            let _ = err_thread.join();
            return Err(DbError::CapExceeded);
        }
        match child.try_wait() {
            Ok(Some(st)) => break st,
            Ok(None) => {
                if Instant::now() >= deadline {
                    let _ = child.kill();
                    let _ = child.wait();
                    let _ = out_thread.join();
                    let _ = err_thread.join();
                    return Err(DbError::Transient("sqlite3 timed out".into()));
                }
                std::thread::sleep(Duration::from_millis(10));
            }
            Err(e) => {
                let _ = child.kill();
                let _ = child.wait();
                let _ = out_thread.join();
                let _ = err_thread.join();
                return Err(DbError::OpenFailed(e.to_string()));
            }
        }
    };

    let out_bytes = out_thread
        .join()
        .map_err(|_| DbError::OpenFailed("stdout thread panicked".into()))?
        .map_err(|e| DbError::OpenFailed(e.to_string()))?;
    let err_bytes = err_thread
        .join()
        .map_err(|_| DbError::OpenFailed("stderr thread panicked".into()))?
        .unwrap_or_default();

    if out_capped.load(Ordering::Relaxed) {
        return Err(DbError::CapExceeded);
    }
    if !status.success() {
        let msg = String::from_utf8_lossy(&err_bytes).trim().to_string();
        return Err(classify_sqlite3_stderr(status.to_string(), msg));
    }
    Ok(out_bytes)
}

#[cfg(unix)]
fn classify_sqlite3_stderr(status: String, msg: String) -> DbError {
    // Only sqlite's own message on the FIRST line counts: on an SQL error the following lines echo a slice of
    // our SQL, which names columns such as `time_busy`. These are SQLite's texts for SQLITE_BUSY / SQLITE_LOCKED.
    let first = msg.lines().next().unwrap_or("").to_ascii_lowercase();
    if first.contains("database is locked") || first.contains("database table is locked") {
        DbError::Transient(msg)
    } else {
        DbError::OpenFailed(if msg.is_empty() {
            format!("sqlite3 exited {status}")
        } else {
            msg
        })
    }
}

pub struct SqliteCliDb {
    pub db_path: PathBuf,
}

impl SqliteCliDb {
    pub fn new(db_path: PathBuf) -> Self {
        Self { db_path }
    }

    fn query<T: for<'de> Deserialize<'de>>(&self, sql: &str) -> Result<Vec<T>, DbError> {
        let bytes = run_sqlite3(&self.db_path, sql)?;
        parse_json_rows(&bytes)
    }
}

fn part_columns(
    msg_id_expr: &str,
    ordinal_expr: &str,
    call_id_expr: &str,
    data_expr: &str,
) -> String {
    format!(
        "{msg_id_expr} AS message_id, \
         {ordinal_expr} AS ordinal, \
         coalesce(json_extract({data_expr}, '$.type'), '') AS kind, \
         CASE WHEN json_extract({data_expr}, '$.type') = 'text' THEN substr(json_extract({data_expr}, '$.text'), 1, 262145) END AS text, \
         {call_id_expr} AS call_id, \
         json_extract({data_expr}, '$.name') AS tool_name, \
         json_extract({data_expr}, '$.state.status') AS status, \
         CASE WHEN json_type({data_expr}, '$.state.input') = 'object' THEN (\
           SELECT json_group_object(\
             k.key, \
             CASE k.type \
               WHEN 'text' THEN substr(k.value, 1, 2000) \
               WHEN 'true' THEN json('true') \
               WHEN 'false' THEN json('false') \
               WHEN 'null' THEN NULL \
               WHEN 'integer' THEN k.value \
               WHEN 'real' THEN k.value \
               ELSE CASE WHEN length(k.value) <= 2000 THEN json(k.value) ELSE substr(k.value, 1, 2000) END \
             END\
           ) \
           FROM json_each({data_expr}, '$.state.input') k\
         ) ELSE substr(json_extract({data_expr}, '$.state.input'), 1, 2000) END AS input, \
         coalesce(\
           nullif(\
             CASE WHEN json_type({data_expr}, '$.state.content') = 'array' THEN \
               substr((\
                 SELECT group_concat(\
                   CASE \
                     WHEN json_extract(value, '$.text') IS NOT NULL \
                       THEN substr(json_extract(value, '$.text'), 1, 4100) \
                     WHEN json_extract(value, '$.type') = 'file' \
                       THEN '[file: ' || substr(coalesce(nullif(json_extract(value, '$.name'), ''), nullif(json_extract(value, '$.uri'), ''), 'file'), 1, 200) || ']' \
                   END, \
                   char(10)\
                 ) \
                 FROM json_each({data_expr}, '$.state.content') \
                 WHERE json_extract(value, '$.text') IS NOT NULL OR json_extract(value, '$.type') = 'file'\
               ), 1, 4500) \
             END, \
             ''\
           ), \
           substr(json_extract({data_expr}, '$.state.output'), 1, 4500), \
           CASE WHEN json_type({data_expr}, '$.state.error') = 'object' \
                THEN substr(coalesce(nullif(json_extract({data_expr}, '$.state.error.message'), ''), json_extract({data_expr}, '$.state.error')), 1, 4500) \
                ELSE substr(json_extract({data_expr}, '$.state.error'), 1, 4500) \
           END, \
           ''\
         ) AS output, \
         json_extract({data_expr}, '$.time.created') AS time_created, \
         json_extract({data_expr}, '$.time.ran') AS time_ran, \
         json_extract({data_expr}, '$.time.completed') AS time_completed"
    )
}

#[derive(Deserialize)]
struct SeqRow {
    seq: i64,
}

impl Db for SqliteCliDb {
    fn sessions(&self) -> Result<Vec<SessionRow>, DbError> {
        self.query(
            "SELECT id, parent_id, directory, time_created, time_updated, time_archived, time_busy, time_idle, revert FROM session_v2;",
        )
    }

    fn session(&self, sid: &str) -> Result<Option<SessionRow>, DbError> {
        if !valid_sql_id(sid) {
            return Err(DbError::OpenFailed("invalid session id".into()));
        }
        let sql = format!(
            "SELECT id, parent_id, directory, time_created, time_updated, time_archived, time_busy, time_idle, revert \
             FROM session_v2 WHERE id = '{sid}' LIMIT 1;"
        );
        Ok(self.query::<SessionRow>(&sql)?.into_iter().next())
    }

    fn message_seq(&self, sid: &str, msg_id: &str) -> Result<Option<i64>, DbError> {
        if !valid_sql_id(sid) || !valid_sql_id(msg_id) {
            return Err(DbError::OpenFailed("invalid id".into()));
        }
        let sql = format!(
            "SELECT seq FROM session_message WHERE session_id = '{sid}' AND id = '{msg_id}' LIMIT 1;"
        );
        Ok(self
            .query::<SeqRow>(&sql)?
            .into_iter()
            .next()
            .map(|r| r.seq))
    }

    fn messages_from(
        &self,
        sid: &str,
        min_seq: i64,
        limit: usize,
    ) -> Result<Vec<MessageRow>, DbError> {
        if !valid_sql_id(sid) {
            return Err(DbError::OpenFailed("invalid session id".into()));
        }
        let sql = format!(
            "SELECT \
               id, \
               seq, \
               time_created, \
               time_updated, \
               type AS kind, \
               substr(json_extract(data, '$.text'), 1, 262145) AS text, \
               coalesce(CASE WHEN json_type(data, '$.files') = 'array' THEN json_array_length(data, '$.files') ELSE 0 END, 0) AS files, \
               CASE WHEN json_type(data, '$.time') IN ('integer', 'real') THEN json_extract(data, '$.time') ELSE json_extract(data, '$.time.created') END AS msg_created, \
               json_extract(data, '$.time.completed') AS completed, \
               json_extract(data, '$.model.providerID') AS provider_id, \
               json_extract(data, '$.model.id') AS model_id, \
               json_extract(data, '$.status') AS status \
             FROM session_message \
             WHERE session_id = '{sid}' AND seq >= {min_seq} \
             ORDER BY seq ASC \
             LIMIT {limit};"
        );
        self.query(&sql)
    }

    fn parts_in_seq_range(
        &self,
        sid: &str,
        lo_seq: i64,
        hi_seq: i64,
    ) -> Result<Vec<PartRow>, DbError> {
        if !valid_sql_id(sid) {
            return Err(DbError::OpenFailed("invalid session id".into()));
        }
        let part_cols = part_columns(
            "p.message_id",
            "p.ordinal",
            "json_extract(p.data, '$.id')",
            "p.data",
        );
        let inline_cols = part_columns(
            "m.id",
            "CAST(je.key AS INTEGER)",
            "CASE WHEN nullif(json_extract(je.value, '$.id'), '') IS NOT NULL THEN m.id || ':' || json_extract(je.value, '$.id') END",
            "je.value",
        );
        let sql = format!(
            "SELECT message_id, ordinal, kind, text, call_id, tool_name, status, input, output, time_created, time_ran, time_completed \
             FROM (\
               SELECT m.seq AS _seq, {part_cols} \
               FROM session_part p \
               JOIN session_message m ON m.id = p.message_id \
               WHERE m.session_id = '{sid}' AND m.seq >= {lo_seq} AND m.seq <= {hi_seq} \
               UNION ALL \
               SELECT m.seq AS _seq, {inline_cols} \
               FROM session_message m, json_each(m.data, '$.content') je \
               WHERE m.session_id = '{sid}' AND m.seq >= {lo_seq} AND m.seq <= {hi_seq} \
                 AND m.type = 'assistant' \
                 AND json_type(m.data, '$.content') = 'array' \
                 AND NOT EXISTS (SELECT 1 FROM session_part sp WHERE sp.message_id = m.id)\
             ) \
             ORDER BY _seq ASC, ordinal ASC;"
        );
        self.query(&sql)
    }

    fn parts_by_keys(&self, keys: &[(String, i64)]) -> Result<Vec<PartRow>, DbError> {
        // Inline content (session_message.data.content[]) only exists in legacy completed sessions
        // before session_part; open/late calls refreshed here only come from live session_part rows.
        if keys.is_empty() {
            return Ok(Vec::new());
        }
        for (mid, _) in keys {
            if !valid_sql_id(mid) {
                return Err(DbError::OpenFailed("invalid message id".into()));
            }
        }
        let part_cols = part_columns(
            "p.message_id",
            "p.ordinal",
            "json_extract(p.data, '$.id')",
            "p.data",
        );
        let values: Vec<String> = keys
            .iter()
            .map(|(mid, ord)| format!("('{mid}',{ord})"))
            .collect();
        let sql = format!(
            "WITH keys(mid, ord) AS (VALUES {}) \
             SELECT {part_cols} \
             FROM session_part p \
             JOIN keys k ON p.message_id = k.mid AND p.ordinal = k.ord;",
            values.join(",")
        );
        self.query(&sql)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn db_path_respects_xdg_last_match_and_default() {
        assert_eq!(
            db_path(
                "opencode --flag XDG_DATA_HOME=/fake XDG_DATA_HOME=/data/xdg/",
                "/Users/alice"
            ),
            PathBuf::from("/data/xdg/opencode/opencode.db")
        );
        assert_eq!(
            db_path("opencode HOME=/Users/alice", "/Users/alice"),
            PathBuf::from("/Users/alice/.local/share/opencode/opencode.db")
        );
        assert_eq!(
            db_path(
                "opencode XDG_DATA_HOME=/old XDG_DATA_HOME= OTHER=1",
                "/home/bob"
            ),
            PathBuf::from("/home/bob/.local/share/opencode/opencode.db")
        );
        // Relative or dash-leading XDG_DATA_HOME must be ignored.
        assert_eq!(
            db_path("opencode XDG_DATA_HOME=relative/dir", "/home/bob"),
            PathBuf::from("/home/bob/.local/share/opencode/opencode.db")
        );
        assert_eq!(
            db_path("opencode XDG_DATA_HOME=-readonly", "/home/bob"),
            PathBuf::from("/home/bob/.local/share/opencode/opencode.db")
        );
    }

    #[test]
    fn non_absolute_db_path_is_refused() {
        let db = SqliteCliDb::new(PathBuf::from("-evil.db"));
        assert!(matches!(
            db.sessions(),
            Err(DbError::OpenFailed(_)) | Err(DbError::NotFound) | Err(DbError::NotSupported)
        ));
        let db_rel = SqliteCliDb::new(PathBuf::from("relative/opencode.db"));
        assert!(matches!(
            db_rel.sessions(),
            Err(DbError::OpenFailed(_)) | Err(DbError::NotFound) | Err(DbError::NotSupported)
        ));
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
        assert!(
            args.windows(2).any(|w| w == ["-init", "/dev/null"]),
            "args: {args:?}"
        );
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

        assert!(matches!(
            parse_json_rows::<SessionRow>(b"not json"),
            Err(DbError::OpenFailed(_))
        ));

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

    #[test]
    fn read_capped_flags_oversized_output() {
        let flag = AtomicBool::new(false);
        let data = [b'a'; 128];
        let out = read_capped(&data[..], 64, &flag).unwrap();
        assert!(flag.load(Ordering::Relaxed));
        assert_eq!(out.len(), 64);

        let flag2 = AtomicBool::new(false);
        let ok = read_capped(&data[..], 128, &flag2).unwrap();
        assert!(!flag2.load(Ordering::Relaxed));
        assert_eq!(ok.len(), 128);
    }

    #[cfg(unix)]
    #[test]
    fn real_sqlite3_readonly_and_queries() {
        let sqlite =
            find_sqlite3().expect("sqlite3 binary MUST exist on unix for this integration test");
        let args: Vec<String> = sqlite3_args(Path::new("/tmp/check.db"))
            .into_iter()
            .map(|s| s.to_string_lossy().into_owned())
            .collect();
        assert!(args.contains(&"-readonly".into()));
        assert!(args.contains(&"-safe".into()));
        assert!(args.windows(2).any(|w| w == ["-init", "/dev/null"]));

        let dir = tempfile::tempdir().unwrap();
        let db_file = dir.path().join("opencode.db");
        let schema = format!(
            "{}{}{}{}{}{}",
            crate::opencode::testdb::SCHEMA,
            crate::opencode::testdb::session(
                "ses_root",
                None,
                "/work/repo",
                1000,
                5000,
                None,
                Some(4000),
                Some(4500),
                Some(r#"{"messageID":"msg_2"}"#)
            ),
            crate::opencode::testdb::session(
                "ses_sub",
                Some("ses_root"),
                "/work/repo",
                2000,
                3000,
                None,
                None,
                None,
                None
            ),
            crate::opencode::testdb::message(
                "msg_1",
                "ses_root",
                "user",
                10,
                1000,
                1000,
                r#"{"time":{"created":1001},"text":"hi","files":["a.rs"],"agents":[]}"#
            ),
            crate::opencode::testdb::message(
                "msg_2",
                "ses_root",
                "assistant",
                25,
                2000,
                2500,
                r#"{"time":{"created":2000,"completed":2500},"model":{"providerID":"openai","id":"gpt-5"},"content":[]}"#
            ),
            crate::opencode::testdb::part(
                "msg_2",
                "ses_root",
                0,
                "text",
                None,
                2000,
                2000,
                r#"{"type":"text","text":"Working"}"#
            ) + &crate::opencode::testdb::part(
                "msg_2",
                "ses_root",
                1,
                "tool",
                Some("functions.bash:0"),
                2100,
                2200,
                r#"{"type":"tool","id":"functions.bash:0","name":"bash","state":{"status":"completed","input":{"command":"pwd"},"content":[{"type":"text","text":"/work/repo"}]},"time":{"created":2100,"ran":2150,"completed":2200}}"#
            ),
        );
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
        assert!(
            out.status.success(),
            "seed sqlite3 failed: {}",
            String::from_utf8_lossy(&out.stderr)
        );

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
        assert!(matches!(
            db.session("ses_1' OR 1=1--"),
            Err(DbError::OpenFailed(_))
        ));
        // Missing DB fails cleanly.
        let missing = SqliteCliDb::new(dir.path().join("nope.db"));
        assert!(matches!(missing.sessions(), Err(DbError::OpenFailed(_))));

        // Prove the DB file bytes and mtime are untouched.
        let after_bytes = std::fs::read(&db_file).unwrap();
        let after_mtime = std::fs::metadata(&db_file).unwrap().modified().unwrap();
        assert_eq!(before_bytes, after_bytes);
        assert_eq!(before_mtime, after_mtime);
    }

    #[cfg(unix)]
    #[test]
    fn real_sqlite3_inline_content_error_object_file_item_and_long_input() {
        let sqlite =
            find_sqlite3().expect("sqlite3 binary MUST exist on unix for this integration test");
        let dir = tempfile::tempdir().unwrap();
        let db_file = dir.path().join("opencode.db");
        let huge_content = "x".repeat(9000);
        let inline_data = serde_json::json!({
            "time": {"created": 2000, "completed": 2500},
            "model": {"providerID": "anthropic", "id": "claude-opus-4"},
            "content": [
                {
                    "type": "reasoning",
                    "text": "internal reasoning",
                    "time": {"created": 2000, "completed": 2050}
                },
                {
                    "type": "text",
                    "text": "Inline reply"
                },
                {
                    "type": "tool",
                    "id": "call_inline_1",
                    "name": "write",
                    "executed": true,
                    "state": {
                        "status": "completed",
                        "input": {
                            "content": huge_content,
                            "path": "/work/repo/out.txt"
                        },
                        "content": [
                            {
                                "type": "file",
                                "mime": "text/plain",
                                "name": "out.txt",
                                "uri": "file:///work/repo/out.txt"
                            }
                        ],
                        "metadata": {}
                    },
                    "time": {"created": 2200, "ran": 2250, "completed": 2300}
                },
                {
                    "type": "tool",
                    "id": "call_inline_2",
                    "name": "bash",
                    "executed": true,
                    "state": {
                        "status": "error",
                        "input": {"command": "false"},
                        "error": {"message": "command failed", "type": "ExecError"},
                        "metadata": {}
                    },
                    "time": {"created": 2350, "ran": 2400, "completed": 2450}
                }
            ]
        })
        .to_string();
        let part_error_data = serde_json::json!({
            "type": "tool",
            "id": "call_part_err",
            "name": "bash",
            "state": {
                "status": "error",
                "input": {"command": "exit 2"},
                "error": {"message": "part command failed", "type": "ExecError"},
                "metadata": {}
            },
            "time": {"created": 3100, "ran": 3150, "completed": 3200}
        })
        .to_string();
        let schema = format!(
            "{}{}{}{}{}{}{}{}",
            crate::opencode::testdb::SCHEMA,
            crate::opencode::testdb::session(
                "ses_inline",
                None,
                "/work/repo",
                1000,
                4000,
                None,
                Some(2000),
                Some(4000),
                None,
            ),
            crate::opencode::testdb::message(
                "msg_1",
                "ses_inline",
                "user",
                10,
                1000,
                1000,
                r#"{"time":{"created":1000},"text":"go","files":[],"agents":[]}"#,
            ),
            crate::opencode::testdb::message(
                "msg_2",
                "ses_inline",
                "assistant",
                20,
                2000,
                2500,
                &inline_data,
            ),
            crate::opencode::testdb::message(
                "msg_3",
                "ses_inline",
                "assistant",
                30,
                3000,
                3200,
                r#"{"time":{"created":3000,"completed":3200},"model":{"providerID":"anthropic","id":"claude-opus-4"},"content":[]}"#,
            ),
            crate::opencode::testdb::part(
                "msg_3",
                "ses_inline",
                0,
                "reasoning",
                None,
                3000,
                3050,
                r#"{"type":"reasoning","text":"drop me from sql","time":{"created":3000,"completed":3050}}"#,
            ),
            crate::opencode::testdb::part(
                "msg_3",
                "ses_inline",
                1,
                "tool",
                Some("call_part_err"),
                3100,
                3200,
                &part_error_data,
            ),
            crate::opencode::testdb::part(
                "msg_3",
                "ses_inline",
                2,
                "text",
                None,
                3200,
                3200,
                r#"{"type":"text","text":"Part reply"}"#,
            ),
        );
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

        let db = SqliteCliDb::new(db_file);
        let parts = db.parts_in_seq_range("ses_inline", 10, 30).unwrap();
        assert_eq!(parts.len(), 7, "4 inline + 3 session_part rows: {parts:?}");

        assert_eq!(parts[0].message_id, "msg_2");
        assert_eq!(parts[0].ordinal, 0);
        assert_eq!(parts[0].kind, "reasoning");
        assert_eq!(parts[0].text, None, "reasoning text should not be selected");

        assert_eq!(parts[1].message_id, "msg_2");
        assert_eq!(parts[1].ordinal, 1);
        assert_eq!(parts[1].kind, "text");
        assert_eq!(parts[1].text.as_deref(), Some("Inline reply"));
        assert_eq!(parts[1].time_created, None);

        assert_eq!(parts[2].message_id, "msg_2");
        assert_eq!(parts[2].ordinal, 2);
        assert_eq!(parts[2].kind, "tool");
        assert_eq!(parts[2].call_id.as_deref(), Some("msg_2:call_inline_1"));
        assert_eq!(parts[2].output.as_deref(), Some("[file: out.txt]"));
        let parsed_in: serde_json::Value =
            serde_json::from_str(parts[2].input.as_deref().unwrap()).expect("valid JSON input");
        assert_eq!(parsed_in["path"], "/work/repo/out.txt");

        assert_eq!(parts[3].message_id, "msg_2");
        assert_eq!(parts[3].ordinal, 3);
        assert_eq!(parts[3].call_id.as_deref(), Some("msg_2:call_inline_2"));
        assert_eq!(parts[3].output.as_deref(), Some("command failed"));

        assert_eq!(parts[4].message_id, "msg_3");
        assert_eq!(parts[4].kind, "reasoning");
        assert_eq!(parts[4].text, None, "reasoning text should not be selected");

        assert_eq!(parts[5].message_id, "msg_3");
        assert_eq!(parts[5].output.as_deref(), Some("part command failed"));

        assert_eq!(parts[6].message_id, "msg_3");
        assert_eq!(parts[6].kind, "text");
        assert_eq!(parts[6].text.as_deref(), Some("Part reply"));
        assert_eq!(parts[6].time_created, None);
    }

    #[test]
    fn transient_allow_list_and_json_parse_failure_is_hard_error() {
        assert!(DbError::OpenFailed("sqlite3 timed out".into()).is_transient());
        assert!(DbError::OpenFailed("database is locked".into()).is_transient());

        for msg in [
            "Parse error: no such column: x",
            "Parse error: no such column: busy",
            "unable to open database file",
            "invalid message id",
            "invalid session id",
            "database path must be absolute",
            "database file does not exist",
        ] {
            let err = DbError::OpenFailed(msg.into());
            assert!(!err.is_transient(), "expected hard error for {msg:?}");
            assert_eq!(err.note(), "cannot open OpenCode's database");
        }

        let serde_err = parse_json_rows::<SessionRow>(br#"[{"id":123}]"#).unwrap_err();
        assert!(!serde_err.is_transient());
        assert_eq!(serde_err.note(), "cannot open OpenCode's database");

        #[cfg(unix)]
        {
            assert!(classify_sqlite3_stderr(
                "exit status: 5".into(),
                "Error: in prepare, database is locked (5)".into(),
            )
            .is_transient());
            assert!(classify_sqlite3_stderr(
                "exit status: 6".into(),
                "Error: in prepare, database table is locked (6)".into(),
            )
            .is_transient());
            // On an SQL error sqlite3 echoes a slice of the failing SQL, and our sessions query names the
            // column `time_busy`: a renamed column must be a hard error, not a "busy" database.
            assert!(!classify_sqlite3_stderr(
                "exit status: 1".into(),
                "Parse error near line 1: no such column: revertx\n  ime_updated, time_archived, time_busy, time_idle, revertx FROM session_v2 LIMI\n                                      error here ---^".into(),
            )
            .is_transient());
            assert!(!classify_sqlite3_stderr(
                "exit status: 1".into(),
                "Parse error: no such column: x".into(),
            )
            .is_transient());
        }
    }
}
