//! Append-only JSONL mirror of one OpenCode session (`<cache>/opencode/<sid>.<gen>.jsonl`).

use crate::locate::write_json;
use crate::opencode::db::{valid_session_id, Db, DbError, MessageRow, PartRow, SessionRow};
use serde::{Deserialize, Serialize};
use serde_json::{json, Value};
use std::collections::{HashMap, HashSet};
use std::fs::{File, OpenOptions};
use std::io::Write;
use std::path::{Path, PathBuf};
use std::time::{Duration, Instant, SystemTime};

pub const MAX_TEXT_BYTES: usize = 256 * 1024;
pub const MAX_OPEN_CALLS: usize = 200;
pub const MAX_LATE_CALLS: usize = 200;
pub const DEFAULT_PAGE_SIZE: usize = 300;
pub const MAX_PAGES_PER_CALL: usize = 20;
pub const PRUNE_AGE_MS: i64 = 14 * 86_400 * 1000;
const IDLE_FINISH_MS: i64 = 600 * 1000;
const BUSY_FINISH_MS: i64 = 6 * 3600 * 1000;
const LOCK_WAIT: Duration = Duration::from_secs(3);

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct OpenCall {
    pub message_id: String,
    pub ordinal: i64,
    pub call_id: String,
}

const MISSING_TMP_LEN: u64 = u64::MAX;

const fn missing_tmp_len() -> u64 {
    MISSING_TMP_LEN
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
    #[serde(default = "missing_tmp_len")]
    pub tmp_len: u64,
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

impl State {
    fn empty(db: &Path) -> Self {
        Self {
            gen: 0,
            len: 0,
            seq: -1,
            ord: -1,
            msg_done: false,
            open: Vec::new(),
            late: Vec::new(),
            revert: None,
            db: db.to_string_lossy().into_owned(),
            last_sync_ms: 0,
            building: None,
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SyncStatus {
    pub path: Option<String>,
    pub note: Option<String>,
    pub hard_error: bool,
    pub entry_path: Option<String>,
}

/// The `<cache>/opencode` folder beside `cache_path`, or `None` if it is a symlink or non-directory.
pub fn mirror_dir(cache_path: &Path) -> Option<PathBuf> {
    let d = cache_path.with_file_name("opencode");
    match std::fs::symlink_metadata(&d) {
        Ok(m) if m.file_type().is_symlink() || !m.is_dir() => None,
        _ => Some(d),
    }
}

/// Parses `<dir>/<sid>.<gen>.jsonl` when `<sid>` matches `^ses_[A-Za-z0-9]+$` and `<gen>` >= 1.
pub fn parse_mirror_path(path: &str) -> Option<(PathBuf, String, u64)> {
    let p = Path::new(path);
    let dir = p.parent()?.to_path_buf();
    let name = p.file_name()?.to_str()?;
    let stem = name.strip_suffix(".jsonl")?;
    let (sid, gen_s) = stem.rsplit_once('.')?;
    if !valid_session_id(sid) || gen_s.is_empty() || !gen_s.bytes().all(|b| b.is_ascii_digit()) {
        return None;
    }
    let gen: u64 = gen_s.parse().ok()?;
    if gen == 0 {
        return None;
    }
    Some((dir, sid.to_string(), gen))
}

pub fn intended_path(dir: &Path, sid: &str, gen: u64) -> String {
    dir.join(format!("{sid}.{gen}.jsonl"))
        .to_string_lossy()
        .into_owned()
}

fn state_path(dir: &Path, sid: &str) -> PathBuf {
    dir.join(format!("{sid}.state"))
}

fn lock_path(dir: &Path, sid: &str) -> PathBuf {
    dir.join(format!("{sid}.lock"))
}

fn tmp_path(dir: &Path, sid: &str, gen: u64) -> PathBuf {
    dir.join(format!("{sid}.{gen}.jsonl.tmp"))
}

fn gen_path(dir: &Path, sid: &str, gen: u64) -> PathBuf {
    dir.join(format!("{sid}.{gen}.jsonl"))
}

/// True when `<sid>.state` or any `<sid>.<gen>.jsonl.tmp` exists in `dir`.
pub fn in_progress(dir: &Path, sid: &str) -> bool {
    if !valid_session_id(sid) {
        return false;
    }
    if state_path(dir, sid).exists() {
        return true;
    }
    let prefix = format!("{sid}.");
    std::fs::read_dir(dir).ok().is_some_and(|rd| {
        rd.filter_map(|e| e.ok()).any(|e| {
            let n = e.file_name();
            let s = n.to_string_lossy();
            s.starts_with(&prefix) && s.ends_with(".jsonl.tmp")
        })
    })
}

fn read_state(dir: &Path, sid: &str) -> Option<State> {
    let bytes = std::fs::read(state_path(dir, sid)).ok()?;
    serde_json::from_slice(&bytes).ok()
}

/// Marks `sid` as picked when sync is deferred due to the call time budget, so the pick stays in progress.
pub fn mark_picked(dir: &Path, sid: &str, db_path: &Path) -> String {
    if !valid_session_id(sid) {
        return intended_path(dir, sid, 1);
    }
    let _ = ensure_dir(dir);
    if let Some(st) = read_state(dir, sid) {
        if let Some(b) = &st.building {
            return intended_path(dir, sid, b.gen);
        }
        if st.gen > 0 && gen_path(dir, sid, st.gen).exists() {
            return intended_path(dir, sid, st.gen);
        }
    } else {
        write_json(&State::empty(db_path), Some(&state_path(dir, sid)));
    }
    let next = max_existing_gen(dir, sid).saturating_add(1).max(1);
    intended_path(dir, sid, next)
}

fn ensure_dir(dir: &Path) -> std::io::Result<()> {
    let mut b = std::fs::DirBuilder::new();
    b.recursive(true);
    #[cfg(unix)]
    {
        use std::os::unix::fs::DirBuilderExt;
        b.mode(0o700);
    }
    b.create(dir)?;
    if std::fs::symlink_metadata(dir)?.file_type().is_symlink() {
        return Err(std::io::Error::other("mirror dir is a symlink"));
    }
    Ok(())
}

fn open_private(path: &Path, append: bool, truncate: bool) -> std::io::Result<File> {
    if std::fs::symlink_metadata(path).is_ok_and(|m| m.file_type().is_symlink()) {
        return Err(std::io::Error::new(
            std::io::ErrorKind::InvalidInput,
            "refusing to follow symlink",
        ));
    }
    let mut o = OpenOptions::new();
    o.write(true).create(true);
    if append {
        o.append(true);
    } else if truncate {
        o.truncate(true);
    }
    #[cfg(unix)]
    {
        use std::os::unix::fs::OpenOptionsExt;
        o.mode(0o600);
    }
    o.open(path)
}

fn acquire_lock(dir: &Path, sid: &str) -> std::io::Result<Option<File>> {
    let lp = lock_path(dir, sid);
    if std::fs::symlink_metadata(&lp).is_ok_and(|m| m.file_type().is_symlink()) {
        return Err(std::io::Error::new(
            std::io::ErrorKind::InvalidInput,
            "refusing to follow symlink",
        ));
    }
    let mut o = OpenOptions::new();
    o.read(true).write(true).create(true);
    #[cfg(unix)]
    {
        use std::os::unix::fs::OpenOptionsExt;
        o.mode(0o600);
    }
    let f = o.open(lp)?;
    let deadline = Instant::now() + LOCK_WAIT;
    loop {
        match f.try_lock() {
            Ok(()) => return Ok(Some(f)),
            Err(std::fs::TryLockError::WouldBlock) => {
                if Instant::now() >= deadline {
                    return Ok(None);
                }
                std::thread::sleep(Duration::from_millis(10));
            }
            Err(std::fs::TryLockError::Error(e)) => return Err(e),
        }
    }
}

fn max_existing_gen(dir: &Path, sid: &str) -> u64 {
    let prefix = format!("{sid}.");
    let Ok(rd) = std::fs::read_dir(dir) else {
        return 0;
    };
    let mut max_g = 0u64;
    for entry in rd.filter_map(|e| e.ok()) {
        let name = entry.file_name();
        let s = name.to_string_lossy();
        let Some(rest) = s.strip_prefix(&prefix) else {
            continue;
        };
        let num = rest
            .strip_suffix(".jsonl")
            .or_else(|| rest.strip_suffix(".jsonl.tmp"));
        if let Some(g) = num.and_then(|n| n.parse::<u64>().ok()) {
            max_g = max_g.max(g);
        }
    }
    max_g
}

fn delete_generations_older_than(dir: &Path, sid: &str, keep_cur: u64, keep_prev: u64) {
    let prefix = format!("{sid}.");
    let Ok(rd) = std::fs::read_dir(dir) else {
        return;
    };
    for entry in rd.filter_map(|e| e.ok()) {
        let name = entry.file_name();
        let s = name.to_string_lossy();
        let Some(rest) = s.strip_prefix(&prefix) else {
            continue;
        };
        if let Some(num) = rest.strip_suffix(".jsonl") {
            if let Ok(g) = num.parse::<u64>() {
                if g != keep_cur && (keep_prev == 0 || g != keep_prev) {
                    let _ = std::fs::remove_file(entry.path());
                }
            }
        } else if rest.ends_with(".jsonl.tmp") {
            let _ = std::fs::remove_file(entry.path());
        }
    }
}

fn cut_256k(s: &str) -> String {
    if s.len() <= MAX_TEXT_BYTES {
        return s.to_string();
    }
    let mut i = MAX_TEXT_BYTES;
    while i > 0 && !s.is_char_boundary(i) {
        i -= 1;
    }
    format!("{}…[cut]", &s[..i])
}

fn revert_message_id(revert: Option<&str>) -> Option<String> {
    let raw = revert?;
    let val: Value = serde_json::from_str(raw).ok()?;
    val.get("messageID")
        .and_then(Value::as_str)
        .filter(|s| !s.is_empty())
        .map(str::to_string)
}

fn model_string(m: &MessageRow) -> Option<String> {
    match (
        m.provider_id.as_deref().filter(|s| !s.is_empty()),
        m.model_id.as_deref().filter(|s| !s.is_empty()),
    ) {
        (Some(p), Some(id)) => Some(format!("{p}/{id}")),
        (None, Some(id)) => Some(id.to_string()),
        _ => None,
    }
}

fn is_session_busy(sess: &SessionRow) -> bool {
    match (sess.time_busy, sess.time_idle) {
        (Some(b), Some(i)) => i < b,
        (Some(_), None) => true,
        (None, _) => false,
    }
}

fn is_finishing_message(kind: &str) -> bool {
    matches!(kind, "user" | "assistant" | "idle" | "compaction")
}

fn is_message_finished(
    m: &MessageRow,
    has_later_message: bool,
    session_busy: bool,
    now_ms: i64,
) -> bool {
    if m.completed.is_some() || has_later_message {
        return true;
    }
    let age = now_ms.saturating_sub(m.time_updated);
    if session_busy {
        age > BUSY_FINISH_MS
    } else {
        age > IDLE_FINISH_MS
    }
}

fn call_id_of(p: &PartRow) -> String {
    p.call_id
        .as_deref()
        .filter(|s| !s.is_empty())
        .map(str::to_string)
        .unwrap_or_else(|| format!("{}:{}", p.message_id, p.ordinal))
}

fn emit_line(out: &mut Vec<String>, v: Value) {
    if let Ok(s) = serde_json::to_string(&v) {
        out.push(s);
    }
}

fn emit_result(out: &mut Vec<String>, id: &str, ok: bool, output: &str, ts: i64) {
    emit_line(
        out,
        json!({
            "oc": 1,
            "k": "result",
            "id": id,
            "ok": ok,
            "output": cut_256k(output),
            "ts": ts,
        }),
    );
}

fn push_late(late: &mut Vec<OpenCall>, call: OpenCall) {
    if late.len() >= MAX_LATE_CALLS {
        late.remove(0);
    }
    late.push(call);
}

fn push_open(
    open: &mut Vec<OpenCall>,
    late: &mut Vec<OpenCall>,
    out: &mut Vec<String>,
    call: OpenCall,
    ts: i64,
) {
    if open.len() >= MAX_OPEN_CALLS {
        let oldest = open.remove(0);
        emit_result(out, &oldest.call_id, false, "interrupted", ts);
        push_late(late, oldest);
    }
    open.push(call);
}

fn part_result_ts(p: &PartRow, fallback: i64) -> i64 {
    p.time_completed
        .or(p.time_ran)
        .or(p.time_created)
        .unwrap_or(fallback)
}

struct WalkCursor {
    seq: i64,
    ord: i64,
    msg_done: bool,
    open: Vec<OpenCall>,
    late: Vec<OpenCall>,
}

fn emit_tool_and_maybe_result(
    p: &PartRow,
    m: &MessageRow,
    model: Option<&str>,
    msg_finished: bool,
    cur: &mut WalkCursor,
    out: &mut Vec<String>,
) {
    let cid = call_id_of(p);
    let name = p.tool_name.as_deref().unwrap_or("tool");
    let input_val: Value = match p.input.as_deref() {
        Some(raw) if !raw.is_empty() => match serde_json::from_str::<Value>(raw) {
            Ok(v @ Value::Object(_)) => v,
            _ => Value::String(cut_256k(raw)),
        },
        _ => json!({}),
    };
    let ts = p
        .time_created
        .or(p.time_ran)
        .or(m.msg_created)
        .unwrap_or(m.time_created);
    let mut line = json!({
        "oc": 1,
        "k": "tool",
        "id": cid,
        "name": name,
        "input": input_val,
        "ts": ts,
    });
    if let Some(model_s) = model {
        line["message"] = json!({"model": model_s});
    }
    emit_line(out, line);

    let status = p.status.as_deref().unwrap_or("");
    if status == "completed" || status == "error" {
        let ok = status != "error";
        let output = p.output.as_deref().unwrap_or("");
        emit_result(out, &cid, ok, output, part_result_ts(p, m.time_updated));
    } else if msg_finished {
        let call = OpenCall {
            message_id: p.message_id.clone(),
            ordinal: p.ordinal,
            call_id: cid.clone(),
        };
        emit_result(out, &cid, false, "interrupted", m.time_updated);
        push_late(&mut cur.late, call);
    } else {
        let call = OpenCall {
            message_id: p.message_id.clone(),
            ordinal: p.ordinal,
            call_id: cid,
        };
        push_open(&mut cur.open, &mut cur.late, out, call, ts);
    }
}

fn next_page_has_finishing(
    db: &dyn Db,
    sid: &str,
    msgs: &[MessageRow],
    next_raw: Option<&MessageRow>,
    revert_seq: Option<i64>,
    page_size: usize,
) -> Result<bool, DbError> {
    let Some(first) = next_raw else {
        return Ok(false);
    };
    if revert_seq.is_some_and(|rs| first.seq >= rs) {
        return Ok(false);
    }
    let mut needs_check = false;
    for m in msgs.iter().rev() {
        if is_finishing_message(&m.kind) {
            needs_check = m.completed.is_none()
                && (m.kind == "assistant"
                    || (m.kind == "compaction"
                        && m.status.as_deref() != Some("completed")
                        && m.status.as_deref() != Some("failed")));
            break;
        }
    }
    if !needs_check || is_finishing_message(&first.kind) {
        return Ok(is_finishing_message(&first.kind));
    }
    let step = page_size.max(1);
    let mut probe_seq = first.seq.saturating_add(1);
    for _ in 0..MAX_PAGES_PER_CALL {
        let batch = db.messages_from(sid, probe_seq, step)?;
        if batch.is_empty() {
            return Ok(false);
        }
        for m in &batch {
            if revert_seq.is_some_and(|rs| m.seq >= rs) {
                return Ok(false);
            }
            if is_finishing_message(&m.kind) {
                return Ok(true);
            }
        }
        if batch.len() < step {
            return Ok(false);
        }
        probe_seq = batch[batch.len() - 1].seq.saturating_add(1);
    }
    Ok(false)
}

/// Walks `msgs` in `seq` order, updating `cur`. Returns `true` if walking stopped on an unfinished assistant message.
fn walk_messages(
    msgs: &[MessageRow],
    parts: &[PartRow],
    next_page_finishing: bool,
    session_busy: bool,
    now_ms: i64,
    cur: &mut WalkCursor,
    out: &mut Vec<String>,
) -> bool {
    let mut by_msg: HashMap<&str, Vec<&PartRow>> = HashMap::new();
    for p in parts {
        by_msg.entry(p.message_id.as_str()).or_default().push(p);
    }
    for list in by_msg.values_mut() {
        list.sort_by_key(|p| p.ordinal);
    }

    for (i, m) in msgs.iter().enumerate() {
        let (mut cur_ord, mut msg_done) = if m.seq == cur.seq {
            (cur.ord, cur.msg_done)
        } else {
            (-1, false)
        };
        let ts = m.msg_created.unwrap_or(m.time_created);
        match m.kind.as_str() {
            "user" => {
                if !msg_done {
                    let text = cut_256k(m.text.as_deref().unwrap_or(""));
                    emit_line(
                        out,
                        json!({
                            "oc": 1,
                            "k": "user",
                            "id": m.id,
                            "ts": ts,
                            "text": text,
                            "files": m.files,
                        }),
                    );
                    msg_done = true;
                }
                cur.seq = m.seq;
                cur.ord = cur_ord;
                cur.msg_done = msg_done;
            }
            "compaction" => {
                let status = m.status.as_deref();
                if status != Some("completed") && status != Some("failed") {
                    let has_later = msgs[i + 1..]
                        .iter()
                        .any(|later| is_finishing_message(&later.kind))
                        || next_page_finishing;
                    if !is_message_finished(m, has_later, session_busy, now_ms) {
                        return true;
                    }
                }
                if !msg_done && status == Some("completed") {
                    emit_line(
                        out,
                        json!({
                            "oc": 1,
                            "k": "status",
                            "id": m.id,
                            "text": "Context compacted",
                            "ts": ts,
                        }),
                    );
                }
                msg_done = true;
                cur.seq = m.seq;
                cur.ord = cur_ord;
                cur.msg_done = msg_done;
            }
            "assistant" => {
                let has_later = msgs[i + 1..]
                    .iter()
                    .any(|later| is_finishing_message(&later.kind))
                    || next_page_finishing;
                let finished = is_message_finished(m, has_later, session_busy, now_ms);
                let model = model_string(m);
                let mparts = by_msg.get(m.id.as_str()).map(Vec::as_slice).unwrap_or(&[]);
                let mut stopped_in_parts = false;
                for (pi, p) in mparts.iter().enumerate() {
                    if p.ordinal <= cur_ord {
                        continue;
                    }
                    let has_later_part = pi + 1 < mparts.len();
                    match p.kind.as_str() {
                        "reasoning" => {
                            cur_ord = p.ordinal;
                        }
                        "text" => {
                            if !has_later_part && !finished {
                                stopped_in_parts = true;
                                break;
                            }
                            let t = cut_256k(p.text.as_deref().unwrap_or(""));
                            let pts = p.time_created.or(m.msg_created).unwrap_or(m.time_created);
                            let mut line = json!({
                                "oc": 1,
                                "k": "text",
                                "id": format!("{}:{}", m.id, p.ordinal),
                                "ts": pts,
                                "text": t,
                            });
                            if let Some(model_s) = model.as_deref() {
                                line["message"] = json!({"model": model_s});
                            }
                            emit_line(out, line);
                            cur_ord = p.ordinal;
                        }
                        "tool" => {
                            let status = p.status.as_deref().unwrap_or("");
                            if (status == "streaming" || status == "pending") && !finished {
                                stopped_in_parts = true;
                                break;
                            }
                            emit_tool_and_maybe_result(p, m, model.as_deref(), finished, cur, out);
                            cur_ord = p.ordinal;
                        }
                        _ => {
                            cur_ord = p.ordinal;
                        }
                    }
                }
                if finished && !stopped_in_parts {
                    // Close any remaining open calls belonging to this finished message.
                    let mut keep = Vec::with_capacity(cur.open.len());
                    for call in cur.open.drain(..) {
                        if call.message_id == m.id {
                            emit_result(out, &call.call_id, false, "interrupted", m.time_updated);
                            push_late(&mut cur.late, call);
                        } else {
                            keep.push(call);
                        }
                    }
                    cur.open = keep;
                }
                cur.seq = m.seq;
                cur.ord = cur_ord;
                cur.msg_done = true;
                if !finished || stopped_in_parts {
                    return true;
                }
            }
            _ => {
                // Other message types (idle, synthetic, system, model-switched, ...) are skipped.
                cur.seq = m.seq;
                cur.ord = cur_ord;
                cur.msg_done = true;
            }
        }
    }
    false
}

fn append_lines(file: &mut File, lines: &[String]) -> std::io::Result<u64> {
    let mut written = 0u64;
    for l in lines {
        file.write_all(l.as_bytes())?;
        file.write_all(b"\n")?;
        written += l.len() as u64 + 1;
    }
    file.flush()?;
    Ok(written)
}

fn refresh_open_and_late(
    db: &dyn Db,
    cur: &mut WalkCursor,
    out: &mut Vec<String>,
) -> Result<(), DbError> {
    if cur.open.is_empty() && cur.late.is_empty() {
        return Ok(());
    }
    let mut keys: Vec<(String, i64)> = Vec::with_capacity(cur.open.len() + cur.late.len());
    let mut seen: HashSet<(String, i64)> = HashSet::new();
    for c in cur.open.iter().chain(cur.late.iter()) {
        let k = (c.message_id.clone(), c.ordinal);
        if seen.insert(k.clone()) {
            keys.push(k);
        }
    }
    let parts = db.parts_by_keys(&keys)?;
    let by_key: HashMap<(&str, i64), &PartRow> = parts
        .iter()
        .map(|p| ((p.message_id.as_str(), p.ordinal), p))
        .collect();

    let mut next_open = Vec::with_capacity(cur.open.len());
    for c in cur.open.drain(..) {
        if let Some(&p) = by_key.get(&(c.message_id.as_str(), c.ordinal)) {
            let status = p.status.as_deref().unwrap_or("");
            if status == "completed" || status == "error" {
                let ok = status != "error";
                let output = p.output.as_deref().unwrap_or("");
                emit_result(out, &c.call_id, ok, output, part_result_ts(p, 0));
                continue;
            }
        }
        next_open.push(c);
    }
    cur.open = next_open;

    let mut next_late = Vec::with_capacity(cur.late.len());
    for c in cur.late.drain(..) {
        if let Some(&p) = by_key.get(&(c.message_id.as_str(), c.ordinal)) {
            let status = p.status.as_deref().unwrap_or("");
            if status == "completed" || status == "error" {
                let ok = status != "error";
                let output = p.output.as_deref().unwrap_or("");
                emit_result(out, &c.call_id, ok, output, part_result_ts(p, 0));
                continue;
            }
        }
        next_late.push(c);
    }
    cur.late = next_late;
    Ok(())
}

fn prev_existing_path(dir: &Path, sid: &str, state: &State) -> Option<String> {
    if state.gen > 0 {
        let p = gen_path(dir, sid, state.gen);
        if p.exists() {
            return Some(p.to_string_lossy().into_owned());
        }
    }
    None
}

fn hard_err(err: DbError) -> SyncStatus {
    SyncStatus {
        path: None,
        note: Some(err.note().into()),
        hard_error: true,
        entry_path: None,
    }
}

fn db_err(err: DbError, dir: &Path, sid: &str, state: &State) -> SyncStatus {
    if err.is_transient() {
        let prev = prev_existing_path(dir, sid, state);
        let entry = state
            .building
            .as_ref()
            .map(|b| intended_path(dir, sid, b.gen))
            .or_else(|| prev.clone())
            .unwrap_or_else(|| intended_path(dir, sid, 1));
        return SyncStatus {
            path: prev.clone(),
            note: prev.is_none().then(|| "reading this chat…".into()),
            hard_error: false,
            entry_path: Some(entry),
        };
    }
    hard_err(err)
}

pub fn sync(sid: &str, db_path: &Path, dir: &Path, db: &dyn Db, now_ms: i64) -> SyncStatus {
    sync_with_page_size(sid, db_path, dir, db, now_ms, DEFAULT_PAGE_SIZE)
}

pub fn sync_with_page_size(
    sid: &str,
    db_path: &Path,
    dir: &Path,
    db: &dyn Db,
    now_ms: i64,
    page_size: usize,
) -> SyncStatus {
    if !valid_session_id(sid) {
        return hard_err(DbError::OpenFailed("invalid session id".into()));
    }
    if let Err(e) = ensure_dir(dir) {
        return hard_err(DbError::OpenFailed(e.to_string()));
    }

    let _lock = match acquire_lock(dir, sid) {
        Ok(Some(f)) => f,
        Ok(None) => {
            let st = read_state(dir, sid).unwrap_or_else(|| State::empty(db_path));
            let prev = prev_existing_path(dir, sid, &st);
            let entry = st
                .building
                .as_ref()
                .map(|b| intended_path(dir, sid, b.gen))
                .or_else(|| prev.clone())
                .unwrap_or_else(|| intended_path(dir, sid, 1));
            return SyncStatus {
                path: prev.clone(),
                note: prev.is_none().then(|| "reading this chat…".into()),
                hard_error: false,
                entry_path: Some(entry),
            };
        }
        Err(e) => return hard_err(DbError::OpenFailed(e.to_string())),
    };

    let mut state = read_state(dir, sid).unwrap_or_else(|| State::empty(db_path));
    state.db = db_path.to_string_lossy().into_owned();

    // Rate limit: at most one refresh per second once a generation is committed and not building.
    if state.building.is_none()
        && state.gen > 0
        && state.last_sync_ms > 0
        && now_ms >= state.last_sync_ms
        && now_ms - state.last_sync_ms < 1000
    {
        let p = gen_path(dir, sid, state.gen);
        if std::fs::metadata(&p).is_ok_and(|m| m.len() == state.len) {
            let s = p.to_string_lossy().into_owned();
            return SyncStatus {
                path: Some(s.clone()),
                note: None,
                hard_error: false,
                entry_path: Some(s),
            };
        }
    }

    let sess = match db.session(sid) {
        Ok(Some(s)) => s,
        Ok(None) => return hard_err(DbError::SessionNotFound),
        Err(e) => return db_err(e, dir, sid, &state),
    };
    let session_busy = is_session_busy(&sess);
    let revert_seq = match revert_message_id(sess.revert.as_deref()) {
        Some(mid) => match db.message_seq(sid, &mid) {
            Ok(s) => s,
            Err(e) => return db_err(e, dir, sid, &state),
        },
        None => None,
    };

    // Determine whether we continue an existing build, need a fresh generation build, or can append incrementally.
    let mut need_rebuild = state.gen == 0 || sess.revert != state.revert;
    if !need_rebuild && state.building.is_none() {
        let cur_file = gen_path(dir, sid, state.gen);
        let len_ok = std::fs::metadata(&cur_file).is_ok_and(|m| m.len() == state.len);
        if !len_ok {
            need_rebuild = true;
        } else if state.seq >= 0 {
            match db.messages_from(sid, state.seq, 1) {
                Ok(head) if head.first().is_some_and(|m| m.seq == state.seq) => {}
                Ok(_) => need_rebuild = true,
                Err(e) => return db_err(e, dir, sid, &state),
            }
        }
    }

    if let Some(b) = &state.building {
        let tp = tmp_path(dir, sid, b.gen);
        let len_ok = b.tmp_len != MISSING_TMP_LEN
            && std::fs::symlink_metadata(&tp)
                .is_ok_and(|m| !m.file_type().is_symlink() && m.is_file() && m.len() >= b.tmp_len);
        if b.revert == sess.revert && len_ok {
            need_rebuild = false;
        } else {
            state.building = None;
            need_rebuild = true;
        }
    }

    if need_rebuild || state.building.is_some() {
        let mut build = match state.building.take() {
            Some(b) => b,
            None => {
                let next_gen = max_existing_gen(dir, sid)
                    .max(state.gen)
                    .saturating_add(1)
                    .max(1);
                let tp = tmp_path(dir, sid, next_gen);
                if let Err(e) = open_private(&tp, false, true) {
                    return hard_err(DbError::OpenFailed(e.to_string()));
                }
                BuildProgress {
                    gen: next_gen,
                    next_seq: 0,
                    page_size: page_size.max(1),
                    last_seq: -1,
                    last_ord: -1,
                    last_msg_done: false,
                    open: Vec::new(),
                    late: Vec::new(),
                    revert: sess.revert.clone(),
                    tmp_len: 0,
                }
            }
        };

        let tp = tmp_path(dir, sid, build.gen);
        match std::fs::symlink_metadata(&tp) {
            Ok(m) if m.file_type().is_symlink() => {
                return hard_err(DbError::OpenFailed("refusing to follow symlink".into()));
            }
            Ok(m) if m.len() != build.tmp_len => {
                if let Err(e) =
                    open_private(&tp, false, false).and_then(|f| f.set_len(build.tmp_len))
                {
                    return hard_err(DbError::OpenFailed(e.to_string()));
                }
            }
            _ => {}
        }
        let mut tmp_file = match open_private(&tp, true, false) {
            Ok(f) => f,
            Err(e) => return hard_err(DbError::OpenFailed(e.to_string())),
        };
        let mut cur = WalkCursor {
            seq: build.last_seq,
            ord: build.last_ord,
            msg_done: build.last_msg_done,
            open: std::mem::take(&mut build.open),
            late: std::mem::take(&mut build.late),
        };

        let mut pages_done = 0usize;
        let mut halvings = 0usize;
        let mut completed = false;

        while pages_done < MAX_PAGES_PER_CALL {
            let raw_msgs = match db.messages_from(sid, build.next_seq, build.page_size + 1) {
                Ok(m) => m,
                Err(DbError::CapExceeded) if build.page_size > 1 && halvings < 16 => {
                    build.page_size = (build.page_size / 2).max(1);
                    halvings += 1;
                    continue;
                }
                Err(e) => return db_err(e, dir, sid, &state),
            };

            let next_raw = raw_msgs.get(build.page_size).cloned();
            let next_raw_seq = next_raw.as_ref().map(|m| m.seq);
            let mut msgs = raw_msgs;
            if msgs.len() > build.page_size {
                msgs.truncate(build.page_size);
            }

            let mut hit_revert = false;
            if let Some(rs) = revert_seq {
                if let Some(pos) = msgs.iter().position(|m| m.seq >= rs) {
                    msgs.truncate(pos);
                    hit_revert = true;
                }
            }
            let next_page_exists =
                !hit_revert && next_raw_seq.is_some_and(|s| revert_seq.is_none_or(|rs| s < rs));
            let next_page_finishing = if next_page_exists {
                match next_page_has_finishing(
                    db,
                    sid,
                    &msgs,
                    next_raw.as_ref(),
                    revert_seq,
                    build.page_size,
                ) {
                    Ok(v) => v,
                    Err(e) => return db_err(e, dir, sid, &state),
                }
            } else {
                false
            };

            let parts = if let (Some(first), Some(last)) = (msgs.first(), msgs.last()) {
                match db.parts_in_seq_range(sid, first.seq, last.seq) {
                    Ok(p) => p,
                    Err(DbError::CapExceeded) if msgs.len() > 1 && halvings < 16 => {
                        build.page_size = (msgs.len() / 2).max(1);
                        halvings += 1;
                        continue;
                    }
                    Err(e) => return db_err(e, dir, sid, &state),
                }
            } else {
                Vec::new()
            };

            let mut out = Vec::new();
            let stopped_unfinished = walk_messages(
                &msgs,
                &parts,
                next_page_finishing,
                session_busy,
                now_ms,
                &mut cur,
                &mut out,
            );
            match append_lines(&mut tmp_file, &out) {
                Ok(w) => build.tmp_len += w,
                Err(e) => return hard_err(DbError::OpenFailed(e.to_string())),
            }
            pages_done += 1;

            if stopped_unfinished || hit_revert || !next_page_exists {
                completed = true;
                break;
            }
            if let Some(ns) = next_raw_seq {
                build.next_seq = ns;
            } else {
                completed = true;
                break;
            }
        }

        drop(tmp_file);
        build.last_seq = cur.seq;
        build.last_ord = cur.ord;
        build.last_msg_done = cur.msg_done;
        build.open = cur.open;
        build.late = cur.late;

        if completed {
            let final_path = gen_path(dir, sid, build.gen);
            let final_len = std::fs::metadata(&tp).map(|m| m.len()).unwrap_or(0);
            if let Err(e) = std::fs::rename(&tp, &final_path) {
                return hard_err(DbError::OpenFailed(e.to_string()));
            }
            let prev_gen = state.gen;
            state.gen = build.gen;
            state.len = final_len;
            state.seq = build.last_seq;
            state.ord = build.last_ord;
            state.msg_done = build.last_msg_done;
            state.open = build.open;
            state.late = build.late;
            state.revert = build.revert;
            state.last_sync_ms = now_ms;
            state.building = None;
            write_json(&state, Some(&state_path(dir, sid)));
            delete_generations_older_than(dir, sid, state.gen, prev_gen);
            prune_old(dir, Some(sid), now_ms);
            let s = final_path.to_string_lossy().into_owned();
            return SyncStatus {
                path: Some(s.clone()),
                note: None,
                hard_error: false,
                entry_path: Some(s),
            };
        }

        let intended = intended_path(dir, sid, build.gen);
        let prev = prev_existing_path(dir, sid, &state);
        state.building = Some(build);
        write_json(&state, Some(&state_path(dir, sid)));
        return SyncStatus {
            path: prev.clone(),
            note: prev.is_none().then(|| "reading this chat…".into()),
            hard_error: false,
            entry_path: Some(intended),
        };
    }

    // Incremental append on existing committed generation.
    let mut cur = WalkCursor {
        seq: state.seq,
        ord: state.ord,
        msg_done: state.msg_done,
        open: std::mem::take(&mut state.open),
        late: std::mem::take(&mut state.late),
    };
    let mut out = Vec::new();
    if let Err(e) = refresh_open_and_late(db, &mut cur, &mut out) {
        return db_err(e, dir, sid, &state);
    }

    let mut next_seq = if state.seq >= 0 { state.seq } else { 0 };
    let mut cur_page_size = page_size.max(1);
    let mut halvings = 0usize;
    let mut pages_done = 0usize;

    while pages_done < MAX_PAGES_PER_CALL {
        let raw_msgs = match db.messages_from(sid, next_seq, cur_page_size + 1) {
            Ok(m) => m,
            Err(DbError::CapExceeded) if cur_page_size > 1 && halvings < 16 => {
                cur_page_size = (cur_page_size / 2).max(1);
                halvings += 1;
                continue;
            }
            Err(e) => return db_err(e, dir, sid, &state),
        };
        let next_raw = raw_msgs.get(cur_page_size).cloned();
        let next_raw_seq = next_raw.as_ref().map(|m| m.seq);
        let mut msgs = raw_msgs;
        if msgs.len() > cur_page_size {
            msgs.truncate(cur_page_size);
        }
        let mut hit_revert = false;
        if let Some(rs) = revert_seq {
            if let Some(pos) = msgs.iter().position(|m| m.seq >= rs) {
                msgs.truncate(pos);
                hit_revert = true;
            }
        }
        let next_page_exists =
            !hit_revert && next_raw_seq.is_some_and(|s| revert_seq.is_none_or(|rs| s < rs));
        let next_page_finishing = if next_page_exists {
            match next_page_has_finishing(
                db,
                sid,
                &msgs,
                next_raw.as_ref(),
                revert_seq,
                cur_page_size,
            ) {
                Ok(v) => v,
                Err(e) => return db_err(e, dir, sid, &state),
            }
        } else {
            false
        };

        let parts = if let (Some(first), Some(last)) = (msgs.first(), msgs.last()) {
            match db.parts_in_seq_range(sid, first.seq, last.seq) {
                Ok(p) => p,
                Err(DbError::CapExceeded) if msgs.len() > 1 && halvings < 16 => {
                    cur_page_size = (msgs.len() / 2).max(1);
                    halvings += 1;
                    continue;
                }
                Err(e) => return db_err(e, dir, sid, &state),
            }
        } else {
            Vec::new()
        };

        let stopped = walk_messages(
            &msgs,
            &parts,
            next_page_finishing,
            session_busy,
            now_ms,
            &mut cur,
            &mut out,
        );
        pages_done += 1;
        if stopped || hit_revert || !next_page_exists {
            break;
        }
        if let Some(ns) = next_raw_seq {
            next_seq = ns;
        } else {
            break;
        }
    }

    let cur_file = gen_path(dir, sid, state.gen);
    if !out.is_empty() {
        let mut file = match open_private(&cur_file, true, false) {
            Ok(f) => f,
            Err(e) => return hard_err(DbError::OpenFailed(e.to_string())),
        };
        match append_lines(&mut file, &out) {
            Ok(w) => state.len += w,
            Err(e) => return hard_err(DbError::OpenFailed(e.to_string())),
        }
    }
    state.seq = cur.seq;
    state.ord = cur.ord;
    state.msg_done = cur.msg_done;
    state.open = cur.open;
    state.late = cur.late;
    state.last_sync_ms = now_ms;
    write_json(&state, Some(&state_path(dir, sid)));
    prune_old(dir, Some(sid), now_ms);

    let s = cur_file.to_string_lossy().into_owned();
    SyncStatus {
        path: Some(s.clone()),
        note: None,
        hard_error: false,
        entry_path: Some(s),
    }
}

pub type MakeDb<'a> = dyn Fn(&Path) -> Result<Box<dyn Db>, DbError> + 'a;

/// Refreshes an existing OpenCode entry path on every read call (cache hit or miss).
pub fn refresh(
    entry_path: &str,
    cache_path: Option<&Path>,
    make_db: &MakeDb<'_>,
    now_ms: i64,
) -> SyncStatus {
    let Some(cache) = cache_path else {
        return SyncStatus {
            path: None,
            note: Some("needs a cache folder".into()),
            hard_error: true,
            entry_path: None,
        };
    };
    let Some(expected_dir) = mirror_dir(cache) else {
        return SyncStatus {
            path: None,
            note: Some("needs a cache folder".into()),
            hard_error: true,
            entry_path: None,
        };
    };
    let Some((dir, sid, _gen)) = parse_mirror_path(entry_path) else {
        return SyncStatus {
            path: None,
            note: None,
            hard_error: false,
            entry_path: None,
        };
    };
    if dir != expected_dir {
        return SyncStatus {
            path: None,
            note: None,
            hard_error: false,
            entry_path: None,
        };
    }
    let Some(state) = read_state(&dir, &sid) else {
        return SyncStatus {
            path: None,
            note: None,
            hard_error: false,
            entry_path: None,
        };
    };
    if state.db.is_empty() {
        return SyncStatus {
            path: None,
            note: None,
            hard_error: false,
            entry_path: None,
        };
    }
    let db_path = PathBuf::from(&state.db);
    let db = match make_db(&db_path) {
        Ok(d) => d,
        Err(e) => return hard_err(e),
    };
    sync(&sid, &db_path, &dir, db.as_ref(), now_ms)
}

/// Matches `^ses_[A-Za-z0-9]+\.(\d+\.jsonl(\.tmp)?|state|lock)$` and returns the `<sid>`.
fn prune_sid(name: &str) -> Option<&str> {
    let (sid, rest) = name.split_once('.')?;
    if !valid_session_id(sid) {
        return None;
    }
    if rest == "state" || rest == "lock" {
        return Some(sid);
    }
    let num = rest
        .strip_suffix(".jsonl")
        .or_else(|| rest.strip_suffix(".jsonl.tmp"))?;
    if !num.is_empty() && num.bytes().all(|b| b.is_ascii_digit()) {
        Some(sid)
    } else {
        None
    }
}

/// Best-effort pruning of mirrors unused for 14 days in `dir` (same folder only, never follows symlinks).
pub fn prune_old(dir: &Path, keep_sid: Option<&str>, now_ms: i64) {
    let Ok(rd) = std::fs::read_dir(dir) else {
        return;
    };
    let mut by_sid: HashMap<String, Vec<(PathBuf, i64)>> = HashMap::new();
    for entry in rd.filter_map(|e| e.ok()) {
        let name = entry.file_name();
        let name_s = name.to_string_lossy();
        let Some(sid) = prune_sid(&name_s) else {
            continue;
        };
        if keep_sid == Some(sid) {
            continue;
        }
        let path = entry.path();
        let Ok(meta) = std::fs::symlink_metadata(&path) else {
            continue;
        };
        if meta.file_type().is_symlink() || !meta.is_file() {
            continue;
        }
        let mtime_ms = meta
            .modified()
            .ok()
            .and_then(|t| t.duration_since(SystemTime::UNIX_EPOCH).ok())
            .map(|d| d.as_millis() as i64)
            .unwrap_or(now_ms);
        by_sid
            .entry(sid.to_string())
            .or_default()
            .push((path, mtime_ms));
    }
    for (_sid, files) in by_sid {
        let newest = files.iter().map(|(_, m)| *m).max().unwrap_or(now_ms);
        if now_ms.saturating_sub(newest) > PRUNE_AGE_MS {
            for (p, _) in files {
                let _ = std::fs::remove_file(p);
            }
        }
    }
}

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

        fn messages_from(
            &self,
            _sid: &str,
            min_seq: i64,
            limit: usize,
        ) -> Result<Vec<MessageRow>, DbError> {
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

        fn parts_in_seq_range(
            &self,
            _sid: &str,
            lo_seq: i64,
            hi_seq: i64,
        ) -> Result<Vec<PartRow>, DbError> {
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
                .filter(|p| {
                    keys.iter()
                        .any(|(m, o)| m == &p.message_id && *o == p.ordinal)
                })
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
            status: None,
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
            status: None,
        }
    }

    fn other_msg(id: &str, seq: i64, ts: i64, kind: &str) -> MessageRow {
        MessageRow {
            id: id.into(),
            seq,
            time_created: ts,
            time_updated: ts,
            kind: kind.into(),
            text: None,
            files: 0,
            msg_created: Some(ts),
            completed: None,
            provider_id: None,
            model_id: None,
            status: None,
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

    fn tool_part(
        mid: &str,
        ord: i64,
        call_id: &str,
        name: &str,
        status: &str,
        input: &str,
        output: &str,
    ) -> PartRow {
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
            time_completed: if status == "completed" || status == "error" {
                Some(1200)
            } else {
                None
            },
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
        assert_eq!(
            items1.len(),
            1,
            "unfinished assistant text held back: {items1:?}"
        );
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
        sess.time_idle = Some(4000);
        let (db, shared, _) = MockDb::new(MockData {
            sessions: vec![sess],
            messages: vec![asst_msg("msg_1", 10, 2000, None)],
            parts: vec![tool_part(
                "msg_1",
                0,
                "c1",
                "bash",
                "running",
                "{\"command\":\"sleep 900\"}",
                "",
            )],
            ..Default::default()
        });
        let s1 = sync("ses_1", &db_file, &mdir, &db, 2000 + 700_000);
        let items1 = parse_mirror(s1.path.as_deref().unwrap());
        assert!(
            items1
                .iter()
                .any(|i| matches!(i.kind, ItemKind::PermissionRequest(_))),
            "still running/open: {items1:?}"
        );

        let s2 = sync("ses_1", &db_file, &mdir, &db, 2000 + 6 * 3_600_000 + 1000);
        let items2 = parse_mirror(s2.path.as_deref().unwrap());
        assert!(items2.iter().any(|i| matches!(&i.kind, ItemKind::ToolChips(c) if c[0].calls[0].output.as_deref() == Some("interrupted") && c[0].calls[0].is_error)));

        shared.lock().unwrap().parts[0] = tool_part(
            "msg_1",
            0,
            "c1",
            "bash",
            "completed",
            "{\"command\":\"sleep 900\"}",
            "finished ok",
        );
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
        assert!(
            parse_mirror(&p).is_empty(),
            "streaming tool part must be held back"
        );

        shared.lock().unwrap().parts[0] = tool_part(
            "msg_1",
            0,
            "c1",
            "bash",
            "running",
            "{\"command\":\"ls\"}",
            "",
        );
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
        let mut bytes = std::fs::read(&p1).unwrap();
        bytes.extend_from_slice(b"{\"partial\":");
        std::fs::write(&p1, &bytes).unwrap();

        let s2 = sync("ses_1", &db_file, &mdir, &db, 4000);
        let p2 = s2.path.unwrap();
        assert!(p2.ends_with("ses_1.2.jsonl"), "expected gen 2, got {p2}");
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
        let s1 = sync_with_page_size("ses_1", &db_file, &mdir, &db, 2000, 2);
        assert_eq!(s1.path, None);
        assert_eq!(s1.note.as_deref(), Some("reading this chat…"));
        assert!(!s1.hard_error);
        assert_eq!(
            s1.entry_path.as_deref(),
            Some(mdir.join("ses_1.1.jsonl").to_str().unwrap())
        );
        assert!(in_progress(&mdir, "ses_1"));

        let s2 = sync_with_page_size("ses_1", &db_file, &mdir, &db, 2100, 2);
        let p1 = s2.path.unwrap();
        assert!(p1.ends_with("ses_1.1.jsonl"));
        assert_eq!(s2.note, None);
        assert_eq!(parse_mirror(&p1).len(), 45);

        shared.lock().unwrap().sessions[0].revert = Some(r#"{"messageID":"msg_none"}"#.into());
        let s3 = sync_with_page_size("ses_1", &db_file, &mdir, &db, 4000, 2);
        assert_eq!(s3.path.as_deref(), Some(p1.as_str()));
        assert_eq!(s3.note, None);
        assert_eq!(
            s3.entry_path.as_deref(),
            Some(mdir.join("ses_1.2.jsonl").to_str().unwrap())
        );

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
        assert!(
            raw.contains("…[cut]"),
            "text over 256 KB must be cut with marker"
        );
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
        let _p = s1.path.unwrap();
        let state: State =
            serde_json::from_slice(&std::fs::read(mdir.join("ses_1.state")).unwrap()).unwrap();
        assert_eq!(state.open.len(), 200);
        assert_eq!(state.late.len(), 5);
        assert_eq!(state.seq, 99);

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
        let state2: State =
            serde_json::from_slice(&std::fs::read(mdir.join("ses_1.state")).unwrap()).unwrap();
        assert_eq!(state2.open.len(), 0);
        assert_eq!(state2.late.len(), 200);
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
        let _ = sync("ses_1", &db_file, &mdir, &db, 10_500);
        assert_eq!(queries.load(Ordering::Relaxed), q1);
        let _ = sync("ses_1", &db_file, &mdir, &db, 11_000);
        assert!(queries.load(Ordering::Relaxed) > q1);

        std::fs::write(mdir.join("ses_old1.1.jsonl"), "x").unwrap();
        std::fs::write(mdir.join("ses_old1.2.jsonl.tmp"), "x").unwrap();
        std::fs::write(mdir.join("ses_old1.state"), "{}").unwrap();
        std::fs::write(mdir.join("ses_old1.lock"), "").unwrap();
        std::fs::write(mdir.join("keep_unrelated.txt"), "ok").unwrap();
        let old_time = std::time::UNIX_EPOCH + std::time::Duration::from_secs(100);
        for name in [
            "ses_old1.1.jsonl",
            "ses_old1.2.jsonl.tmp",
            "ses_old1.state",
            "ses_old1.lock",
        ] {
            std::fs::File::options()
                .write(true)
                .open(mdir.join(name))
                .unwrap()
                .set_modified(old_time)
                .unwrap();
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
        let schema = format!(
            "{}{}{}{}{}",
            crate::opencode::testdb::SCHEMA,
            crate::opencode::testdb::session(
                "ses_real1",
                None,
                "/w/r",
                1000,
                3000,
                None,
                Some(2000),
                Some(3000),
                None
            ),
            crate::opencode::testdb::message(
                "msg_1",
                "ses_real1",
                "user",
                10,
                1000,
                1000,
                r#"{"time":{"created":1000},"text":"hello","files":[],"agents":[]}"#
            ),
            crate::opencode::testdb::message(
                "msg_2",
                "ses_real1",
                "assistant",
                20,
                2000,
                3000,
                r#"{"time":{"created":2000,"completed":3000},"model":{"providerID":"anthropic","id":"claude-opus-4"},"content":[]}"#
            ),
            crate::opencode::testdb::part(
                "msg_2",
                "ses_real1",
                0,
                "text",
                None,
                2000,
                2000,
                r#"{"type":"text","text":"world"}"#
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

    #[cfg(unix)]
    #[test]
    fn real_sqlite3_inline_content_syncs_in_order() {
        let sqlite = crate::opencode::db::find_sqlite3().expect("sqlite3 must exist on unix");
        let dir = tempfile::tempdir().unwrap();
        let db_file = dir.path().join("opencode.db");
        let mdir = dir.path().join("opencode");
        let huge_content = "y".repeat(9000);
        let inline_data = serde_json::json!({
            "time": {"created": 2000, "completed": 2500},
            "model": {"providerID": "anthropic", "id": "claude-opus-4"},
            "content": [
                {
                    "type": "reasoning",
                    "text": "skip me",
                    "time": {"created": 2000, "completed": 2050}
                },
                {
                    "type": "text",
                    "text": "Checking files.",
                    "time": {"created": 2100}
                },
                {
                    "type": "tool",
                    "id": "call_in_1",
                    "name": "write",
                    "executed": true,
                    "state": {
                        "status": "completed",
                        "input": {"content": huge_content, "path": "/w/r/note.txt"},
                        "content": [{"type": "file", "mime": "text/plain", "name": "note.txt", "uri": "file:///w/r/note.txt"}],
                        "metadata": {}
                    },
                    "time": {"created": 2200, "ran": 2250, "completed": 2300}
                },
                {
                    "type": "tool",
                    "id": "call_in_2",
                    "name": "bash",
                    "executed": true,
                    "state": {
                        "status": "error",
                        "input": {"command": "exit 1"},
                        "error": {"message": "boom", "type": "ExecError"},
                        "metadata": {}
                    },
                    "time": {"created": 2350, "ran": 2400, "completed": 2450}
                }
            ]
        })
        .to_string();
        let schema = format!(
            "{}{}{}{}",
            crate::opencode::testdb::SCHEMA,
            crate::opencode::testdb::session(
                "ses_in1",
                None,
                "/w/r",
                1000,
                3000,
                None,
                Some(2000),
                Some(3000),
                None,
            ),
            crate::opencode::testdb::message(
                "msg_1",
                "ses_in1",
                "user",
                10,
                1000,
                1000,
                r#"{"time":{"created":1000},"text":"start","files":[],"agents":[]}"#,
            ),
            crate::opencode::testdb::message(
                "msg_2",
                "ses_in1",
                "assistant",
                20,
                2000,
                2500,
                &inline_data,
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

        let db = SqliteCliDb::new(db_file.clone());
        let s = sync("ses_in1", &db_file, &mdir, &db, 5000);
        let p = s.path.unwrap();
        let items = parse_mirror(&p);
        assert_eq!(items.len(), 3, "user + text + tool group: {items:?}");
        assert!(matches!(&items[0].kind, ItemKind::UserText(t) if t == "start"));
        assert!(matches!(&items[1].kind, ItemKind::AssistantText(t) if t == "Checking files."));
        match &items[2].kind {
            ItemKind::ToolChips(chips) => {
                let calls: Vec<_> = chips.iter().flat_map(|c| &c.calls).collect();
                assert_eq!(calls.len(), 2);
                assert_eq!(calls[0].summary, "/w/r/note.txt");
                assert_eq!(calls[0].output.as_deref(), Some("[file: note.txt]"));
                assert!(!calls[0].is_error);
                assert_eq!(calls[1].summary, "exit 1");
                assert_eq!(calls[1].output.as_deref(), Some("boom"));
                assert!(calls[1].is_error);
            }
            other => panic!("expected tool chips, got {other:?}"),
        }
    }

    #[test]
    fn synthetic_and_model_switched_do_not_finish_assistant_message() {
        let dir = tempfile::tempdir().unwrap();
        let db_file = dir.path().join("oc.db");
        let mdir = dir.path().join("opencode");
        let (db, shared, _) = MockDb::new(MockData {
            sessions: vec![base_session("ses_1")],
            messages: vec![
                asst_msg("msg_1", 10, 1000, None),
                other_msg("msg_2", 20, 1500, "synthetic"),
            ],
            parts: vec![tool_part(
                "msg_1",
                0,
                "c1",
                "bash",
                "running",
                "{\"command\":\"sleep 1\"}",
                "",
            )],
            ..Default::default()
        });
        let s1 = sync("ses_1", &db_file, &mdir, &db, 2000);
        let p = s1.path.unwrap();
        let items1 = parse_mirror(&p);
        assert!(
            items1
                .iter()
                .any(|i| matches!(i.kind, ItemKind::PermissionRequest(_))),
            "synthetic message must not interrupt running call: {items1:?}"
        );

        {
            let mut d = shared.lock().unwrap();
            d.parts[0] = tool_part(
                "msg_1",
                0,
                "c1",
                "bash",
                "completed",
                "{\"command\":\"sleep 1\"}",
                "slept",
            );
            d.parts.push(tool_part(
                "msg_1",
                1,
                "c2",
                "bash",
                "completed",
                "{\"command\":\"echo ok\"}",
                "ok",
            ));
            d.parts.push(text_part("msg_1", 2, "after notice"));
            d.messages[0].completed = Some(2500);
            d.messages.push(asst_msg("msg_3", 30, 3000, None));
            d.messages
                .push(other_msg("msg_4", 40, 3500, "model-switched"));
            d.parts.push(text_part("msg_3", 0, "draft"));
        }
        let _ = sync("ses_1", &db_file, &mdir, &db, 4000);
        let items2 = parse_mirror(&p);
        assert!(
            items2.iter().any(|i| matches!(
                &i.kind,
                ItemKind::ToolChips(c)
                    if c.iter().flat_map(|x| &x.calls).any(|call| call.output.as_deref() == Some("ok"))
            )),
            "parts appended after synthetic must not be lost: {items2:?}"
        );
        assert!(
            items2
                .iter()
                .any(|i| matches!(&i.kind, ItemKind::AssistantText(t) if t == "after notice")),
            "text after synthetic must appear: {items2:?}"
        );
        assert!(
            !items2
                .iter()
                .any(|i| matches!(&i.kind, ItemKind::AssistantText(t) if t == "draft")),
            "model-switched must not finish msg_3 early: {items2:?}"
        );

        {
            let mut d = shared.lock().unwrap();
            d.parts.push(text_part("msg_3", 1, "final"));
            d.messages.push(user_msg("msg_5", 50, 4500, "thanks"));
        }
        let _ = sync("ses_1", &db_file, &mdir, &db, 6000);
        let items3 = parse_mirror(&p);
        assert!(
            items3
                .iter()
                .any(|i| matches!(&i.kind, ItemKind::AssistantText(t) if t == "draft")),
            "draft from msg_3 must appear once finished: {items3:?}"
        );
        assert!(
            items3
                .iter()
                .any(|i| matches!(&i.kind, ItemKind::AssistantText(t) if t == "final")),
            "part added after model-switched must not be lost: {items3:?}"
        );
    }

    #[cfg(unix)]
    #[test]
    fn real_sqlite3_failed_compaction_omits_status_and_completed_writes_it() {
        let sqlite = crate::opencode::db::find_sqlite3().expect("sqlite3 must exist on unix");
        let dir = tempfile::tempdir().unwrap();
        let db_file = dir.path().join("opencode.db");
        let mdir = dir.path().join("opencode");
        let schema = format!(
            "{}{}{}{}",
            crate::opencode::testdb::SCHEMA,
            crate::opencode::testdb::session(
                "ses_cmp1",
                None,
                "/w/r",
                1000,
                3000,
                None,
                Some(2000),
                Some(3000),
                None,
            ),
            crate::opencode::testdb::message(
                "msg_1",
                "ses_cmp1",
                "compaction",
                10,
                1000,
                1000,
                r#"{"time":{"created":1000},"reason":"manual","status":"failed","error":{"message":"err","type":"Error"}}"#,
            ),
            crate::opencode::testdb::message(
                "msg_2",
                "ses_cmp1",
                "compaction",
                20,
                2000,
                2500,
                r#"{"time":{"created":2000},"reason":"auto","status":"completed","summary":"done"}"#,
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

        let db = SqliteCliDb::new(db_file.clone());
        let s = sync("ses_cmp1", &db_file, &mdir, &db, 5000);
        let p = s.path.unwrap();
        let items = parse_mirror(&p);
        assert_eq!(
            items.len(),
            1,
            "only completed compaction emits status: {items:?}"
        );
        assert!(matches!(&items[0].kind, ItemKind::Status(t) if t == "Context compacted"));
        assert_eq!(items[0].id, "oc-msg_2");
    }

    #[test]
    fn crash_between_append_and_progress_write_truncates_tmp_without_duplicates() {
        let dir = tempfile::tempdir().unwrap();
        let db_file = dir.path().join("oc.db");
        let mdir = dir.path().join("opencode");
        let msgs: Vec<MessageRow> = (1..=45)
            .map(|i| user_msg(&format!("msg_{i}"), i * 10, 1000 + i, &format!("m{i}")))
            .collect();
        let (db, _, _) = MockDb::new(MockData {
            sessions: vec![base_session("ses_1")],
            messages: msgs,
            ..Default::default()
        });
        let s1 = sync_with_page_size("ses_1", &db_file, &mdir, &db, 2000, 2);
        assert_eq!(s1.path, None);

        // Simulate crash after appending an extra batch to .tmp before saving state.building.
        let tmp = mdir.join("ses_1.1.jsonl.tmp");
        let mut raw = std::fs::read(&tmp).unwrap();
        let dup_line = serde_json::to_string(&json!({
            "oc": 1,
            "k": "user",
            "id": "msg_41",
            "ts": 1041,
            "text": "m41",
            "files": 0,
        }))
        .unwrap();
        raw.extend_from_slice(dup_line.as_bytes());
        raw.push(b'\n');
        std::fs::write(&tmp, &raw).unwrap();

        let s2 = sync_with_page_size("ses_1", &db_file, &mdir, &db, 2100, 2);
        let p1 = s2.path.unwrap();
        let items = parse_mirror(&p1);
        assert_eq!(items.len(), 45, "no duplicate rows after crash resume");
    }

    #[test]
    fn missing_session_reports_own_note() {
        let dir = tempfile::tempdir().unwrap();
        let db_file = dir.path().join("oc.db");
        let mdir = dir.path().join("opencode");
        let (db, _, _) = MockDb::new(MockData::default());
        let s = sync("ses_missing", &db_file, &mdir, &db, 2000);
        assert!(s.hard_error);
        assert_eq!(s.path, None);
        assert_eq!(
            s.note.as_deref(),
            Some("cannot find this session in OpenCode's database")
        );
    }

    #[test]
    fn transient_db_error_keeps_committed_mirror_path() {
        let dir = tempfile::tempdir().unwrap();
        let db_file = dir.path().join("oc.db");
        let mdir = dir.path().join("opencode");
        let (db, shared, _) = MockDb::new(MockData {
            sessions: vec![base_session("ses_1")],
            messages: vec![user_msg("msg_1", 10, 1000, "hi")],
            ..Default::default()
        });
        let s1 = sync("ses_1", &db_file, &mdir, &db, 2000);
        let p1 = s1.path.unwrap();

        shared.lock().unwrap().fail_with = Some(DbError::OpenFailed("database is locked".into()));
        let s2 = sync("ses_1", &db_file, &mdir, &db, 4000);
        assert!(!s2.hard_error, "busy error must be transient");
        assert_eq!(s2.path.as_deref(), Some(p1.as_str()));
        assert_eq!(s2.note, None);

        shared.lock().unwrap().fail_with =
            Some(DbError::OpenFailed("Parse error: no such column: x".into()));
        let s_sql = sync("ses_1", &db_file, &mdir, &db, 5000);
        assert!(s_sql.hard_error, "SQL error must be hard error");
        assert_eq!(s_sql.path, None);
        assert_eq!(
            s_sql.note.as_deref(),
            Some("cannot open OpenCode's database")
        );

        shared.lock().unwrap().fail_with = Some(DbError::OpenFailed("invalid message id".into()));
        let s_id = sync("ses_1", &db_file, &mdir, &db, 5500);
        assert!(s_id.hard_error, "invalid message id must be hard error");
        assert_eq!(s_id.path, None);
        assert_eq!(
            s_id.note.as_deref(),
            Some("cannot open OpenCode's database")
        );

        shared.lock().unwrap().fail_with =
            Some(DbError::OpenFailed("database file does not exist".into()));
        let s3 = sync("ses_1", &db_file, &mdir, &db, 6000);
        assert!(s3.hard_error, "missing db file must remain hard error");
        assert_eq!(s3.path, None);
        assert_eq!(s3.note.as_deref(), Some("cannot open OpenCode's database"));
    }

    #[test]
    fn running_compaction_waits_and_emits_once_completed() {
        let dir = tempfile::tempdir().unwrap();
        let db_file = dir.path().join("oc.db");
        let mdir = dir.path().join("opencode");
        let mut running_cmp = other_msg("msg_2", 20, 2000, "compaction");
        running_cmp.status = Some("running".into());
        let (db, shared, _) = MockDb::new(MockData {
            sessions: vec![base_session("ses_1")],
            messages: vec![user_msg("msg_1", 10, 1000, "hi"), running_cmp],
            ..Default::default()
        });

        let s1 = sync("ses_1", &db_file, &mdir, &db, 5000);
        let p1 = s1.path.unwrap();
        let items1 = parse_mirror(&p1);
        assert_eq!(
            items1.len(),
            1,
            "running compaction must not emit or finish: {items1:?}"
        );
        let st1: State =
            serde_json::from_slice(&std::fs::read(mdir.join("ses_1.state")).unwrap()).unwrap();
        assert_eq!(
            st1.seq, 10,
            "cursor must stay on msg_1 while compaction is running"
        );
        assert!(st1.msg_done);

        {
            let mut d = shared.lock().unwrap();
            d.messages[1].status = Some("completed".into());
            d.messages[1].time_updated = 4000;
        }
        let s2 = sync("ses_1", &db_file, &mdir, &db, 7000);
        assert_eq!(s2.path.as_deref(), Some(p1.as_str()));
        let items2 = parse_mirror(&p1);
        assert_eq!(
            items2.len(),
            2,
            "completed compaction must emit once: {items2:?}"
        );
        assert!(matches!(&items2[1].kind, ItemKind::Status(t) if t == "Context compacted"));
        assert_eq!(items2[1].id, "oc-msg_2");
        let st2: State =
            serde_json::from_slice(&std::fs::read(mdir.join("ses_1.state")).unwrap()).unwrap();
        assert_eq!(st2.seq, 20);
        assert!(st2.msg_done);

        // Running compaction as the very first message also holds cursor at -1 until completed.
        let dir2 = tempfile::tempdir().unwrap();
        let db2_file = dir2.path().join("oc.db");
        let mdir2 = dir2.path().join("opencode");
        let mut first_cmp = other_msg("msg_1", 10, 1000, "compaction");
        first_cmp.status = Some("running".into());
        let (db2, shared2, _) = MockDb::new(MockData {
            sessions: vec![base_session("ses_2")],
            messages: vec![first_cmp],
            ..Default::default()
        });
        let s_first1 = sync("ses_2", &db2_file, &mdir2, &db2, 2000);
        let p_first = s_first1.path.unwrap();
        assert!(parse_mirror(&p_first).is_empty());
        let st_first: State =
            serde_json::from_slice(&std::fs::read(mdir2.join("ses_2.state")).unwrap()).unwrap();
        assert_eq!(st_first.seq, -1);

        shared2.lock().unwrap().messages[0].status = Some("completed".into());
        let _ = sync("ses_2", &db2_file, &mdir2, &db2, 4000);
        let items_first = parse_mirror(&p_first);
        assert_eq!(items_first.len(), 1);
        assert!(matches!(&items_first[0].kind, ItemKind::Status(t) if t == "Context compacted"));
    }

    #[test]
    fn old_state_without_tmp_len_restarts_build_from_scratch() {
        let dir = tempfile::tempdir().unwrap();
        let db_file = dir.path().join("oc.db");
        let mdir = dir.path().join("opencode");
        std::fs::create_dir_all(&mdir).unwrap();
        let old_state = serde_json::json!({
            "gen": 0,
            "len": 0,
            "seq": -1,
            "ord": -1,
            "msg_done": false,
            "open": [],
            "late": [],
            "revert": null,
            "db": db_file.to_string_lossy(),
            "last_sync_ms": 0,
            "building": {
                "gen": 1,
                "next_seq": 30,
                "page_size": 2,
                "last_seq": 20,
                "last_ord": -1,
                "last_msg_done": true,
                "open": [],
                "late": [],
                "revert": null
            }
        });
        std::fs::write(
            mdir.join("ses_1.state"),
            serde_json::to_vec(&old_state).unwrap(),
        )
        .unwrap();
        // Existing non-empty tmp file would have been kept from seq 30 if tmp_len defaulted to 0.
        std::fs::write(mdir.join("ses_1.1.jsonl.tmp"), "stale-tmp-bytes\n").unwrap();

        let (db, _, _) = MockDb::new(MockData {
            sessions: vec![base_session("ses_1")],
            messages: vec![
                user_msg("msg_1", 10, 1000, "first"),
                user_msg("msg_2", 20, 2000, "second"),
                user_msg("msg_3", 30, 3000, "third"),
            ],
            ..Default::default()
        });
        let s = sync_with_page_size("ses_1", &db_file, &mdir, &db, 5000, 10);
        let p = s.path.unwrap();
        let items = parse_mirror(&p);
        assert_eq!(
            items.len(),
            3,
            "old state without tmp_len must restart build from seq 0: {items:?}"
        );
        assert!(matches!(&items[0].kind, ItemKind::UserText(t) if t == "first"));
        assert!(matches!(&items[1].kind, ItemKind::UserText(t) if t == "second"));
        assert!(matches!(&items[2].kind, ItemKind::UserText(t) if t == "third"));
    }

    #[test]
    fn page_boundary_synthetic_does_not_finish_assistant_early() {
        let dir = tempfile::tempdir().unwrap();
        let db_file = dir.path().join("oc.db");
        let mdir = dir.path().join("opencode");
        let (db, shared, _) = MockDb::new(MockData {
            sessions: vec![base_session("ses_1")],
            messages: vec![
                user_msg("msg_1", 10, 1000, "hi"),
                asst_msg("msg_2", 20, 2000, None),
                other_msg("msg_3", 30, 2500, "synthetic"),
            ],
            parts: vec![
                tool_part(
                    "msg_2",
                    0,
                    "c1",
                    "bash",
                    "running",
                    "{\"command\":\"sleep 1\"}",
                    "",
                ),
                text_part("msg_2", 1, "draft"),
            ],
            ..Default::default()
        });

        let s1 = sync_with_page_size("ses_1", &db_file, &mdir, &db, 5000, 2);
        let p = s1.path.unwrap();
        let items1 = parse_mirror(&p);
        assert!(
            !items1
                .iter()
                .any(|i| matches!(&i.kind, ItemKind::AssistantText(t) if t == "draft")),
            "synthetic across page boundary must not finish msg_2 early: {items1:?}"
        );
        assert!(
            items1
                .iter()
                .any(|i| matches!(i.kind, ItemKind::PermissionRequest(_))),
            "running call must stay open across page-boundary synthetic: {items1:?}"
        );

        {
            let mut d = shared.lock().unwrap();
            d.parts[0] = tool_part(
                "msg_2",
                0,
                "c1",
                "bash",
                "completed",
                "{\"command\":\"sleep 1\"}",
                "slept",
            );
            d.parts.push(text_part("msg_2", 2, "final"));
            d.messages
                .push(other_msg("msg_3b", 35, 2600, "model-switched"));
            d.messages.push(user_msg("msg_4", 40, 3000, "next"));
        }
        let s2 = sync_with_page_size("ses_1", &db_file, &mdir, &db, 7000, 2);
        assert_eq!(s2.path.as_deref(), Some(p.as_str()));
        let items2 = parse_mirror(&p);
        assert!(
            items2
                .iter()
                .any(|i| matches!(&i.kind, ItemKind::AssistantText(t) if t == "draft")),
            "draft must appear once finished: {items2:?}"
        );
        assert!(
            items2
                .iter()
                .any(|i| matches!(&i.kind, ItemKind::AssistantText(t) if t == "final")),
            "final must appear: {items2:?}"
        );
        assert!(
            items2
                .iter()
                .any(|i| matches!(&i.kind, ItemKind::UserText(t) if t == "next")),
            "user message after consecutive non-finishing messages must appear: {items2:?}"
        );
    }

    #[cfg(unix)]
    #[test]
    fn real_sqlite3_text_without_time_falls_back_to_message_time() {
        let sqlite = crate::opencode::db::find_sqlite3().expect("sqlite3 must exist on unix");
        let dir = tempfile::tempdir().unwrap();
        let db_file = dir.path().join("opencode.db");
        let mdir = dir.path().join("opencode");
        let inline_data = serde_json::json!({
            "time": {"created": 2000, "completed": 2500},
            "model": {"providerID": "anthropic", "id": "claude-opus-4"},
            "content": [{"type": "text", "text": "Inline no time"}]
        })
        .to_string();
        let schema = format!(
            "{}{}{}{}{}",
            crate::opencode::testdb::SCHEMA,
            crate::opencode::testdb::session(
                "ses_nt1",
                None,
                "/w/r",
                1000,
                4000,
                None,
                Some(2000),
                Some(4000),
                None,
            ),
            crate::opencode::testdb::message(
                "msg_1",
                "ses_nt1",
                "assistant",
                10,
                1900,
                2500,
                &inline_data,
            ),
            crate::opencode::testdb::message(
                "msg_2",
                "ses_nt1",
                "assistant",
                20,
                3000,
                3500,
                r#"{"model":{"providerID":"anthropic","id":"claude-opus-4"},"content":[]}"#,
            ),
            crate::opencode::testdb::part(
                "msg_2",
                "ses_nt1",
                0,
                "text",
                None,
                3100,
                3100,
                r#"{"type":"text","text":"Part no time"}"#,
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

        let db = SqliteCliDb::new(db_file.clone());
        let s = sync("ses_nt1", &db_file, &mdir, &db, 700_000);
        let p = s.path.unwrap();
        let raw = std::fs::read_to_string(&p).unwrap();
        let lines: Vec<Value> = raw
            .lines()
            .filter(|l| !l.is_empty())
            .map(|l| serde_json::from_str(l).unwrap())
            .collect();
        assert_eq!(lines.len(), 2);
        assert_eq!(lines[0]["ts"].as_i64(), Some(2000));
        assert_eq!(lines[1]["ts"].as_i64(), Some(3000));
    }

    #[cfg(unix)]
    #[test]
    fn symlink_at_tmp_is_refused_without_touching_target() {
        let dir = tempfile::tempdir().unwrap();
        let db_file = dir.path().join("oc.db");
        let mdir = dir.path().join("opencode");
        std::fs::create_dir_all(&mdir).unwrap();
        let victim = dir.path().join("victim.txt");
        std::fs::write(&victim, "keep me intact").unwrap();
        let victim_len = std::fs::metadata(&victim).unwrap().len();

        // 1) Resume where tmp length matches `tmp_len`: `open_private` must refuse symlink before appending.
        let st1 = State {
            gen: 0,
            len: 0,
            seq: -1,
            ord: -1,
            msg_done: false,
            open: vec![],
            late: vec![],
            revert: None,
            db: db_file.to_string_lossy().into_owned(),
            last_sync_ms: 0,
            building: Some(BuildProgress {
                gen: 1,
                next_seq: 10,
                page_size: 2,
                last_seq: -1,
                last_ord: -1,
                last_msg_done: false,
                open: vec![],
                late: vec![],
                revert: None,
                tmp_len: victim_len,
            }),
        };
        write_json(&st1, Some(&mdir.join("ses_1.state")));
        std::os::unix::fs::symlink(&victim, mdir.join("ses_1.1.jsonl.tmp")).unwrap();
        let (db1, _, _) = MockDb::new(MockData {
            sessions: vec![base_session("ses_1")],
            messages: vec![user_msg("msg_1", 10, 1000, "hi")],
            ..Default::default()
        });
        let s1 = sync("ses_1", &db_file, &mdir, &db1, 2000);
        assert!(s1.hard_error || s1.path.as_deref() != Some(victim.to_str().unwrap()));
        assert_eq!(std::fs::read_to_string(&victim).unwrap(), "keep me intact");

        // 2) Resume where tmp length differs from `tmp_len`: `set_len` must refuse symlink before truncating.
        let st2 = State {
            gen: 0,
            len: 0,
            seq: -1,
            ord: -1,
            msg_done: false,
            open: vec![],
            late: vec![],
            revert: None,
            db: db_file.to_string_lossy().into_owned(),
            last_sync_ms: 0,
            building: Some(BuildProgress {
                gen: 1,
                next_seq: 10,
                page_size: 2,
                last_seq: -1,
                last_ord: -1,
                last_msg_done: false,
                open: vec![],
                late: vec![],
                revert: None,
                tmp_len: 4,
            }),
        };
        write_json(&st2, Some(&mdir.join("ses_2.state")));
        std::os::unix::fs::symlink(&victim, mdir.join("ses_2.1.jsonl.tmp")).unwrap();
        let (db2, _, _) = MockDb::new(MockData {
            sessions: vec![base_session("ses_2")],
            messages: vec![user_msg("msg_1", 10, 1000, "hi")],
            ..Default::default()
        });
        let _ = sync("ses_2", &db_file, &mdir, &db2, 2000);
        assert_eq!(std::fs::read_to_string(&victim).unwrap(), "keep me intact");
    }

    #[cfg(unix)]
    #[test]
    fn real_sqlite3_duplicate_inline_call_ids_remain_distinct_in_feed() {
        let sqlite = crate::opencode::db::find_sqlite3().expect("sqlite3 must exist on unix");
        let dir = tempfile::tempdir().unwrap();
        let db_file = dir.path().join("opencode.db");
        let mdir = dir.path().join("opencode");
        let inline_msg_a = serde_json::json!({
            "time": {"created": 2000, "completed": 2200},
            "model": {"providerID": "moonshot", "id": "kimi-k2"},
            "content": [{
                "type": "tool",
                "id": "functions.bash:0",
                "name": "bash",
                "executed": true,
                "state": {
                    "status": "completed",
                    "input": {"command": "echo first"},
                    "content": [{"type": "text", "text": "out one"}],
                    "metadata": {}
                },
                "time": {"created": 2050, "ran": 2100, "completed": 2150}
            }]
        })
        .to_string();
        let inline_msg_b = serde_json::json!({
            "time": {"created": 3000, "completed": 3200},
            "model": {"providerID": "moonshot", "id": "kimi-k2"},
            "content": [{
                "type": "tool",
                "id": "functions.bash:0",
                "name": "bash",
                "executed": true,
                "state": {
                    "status": "completed",
                    "input": {"command": "echo second"},
                    "content": [{"type": "text", "text": "out two"}],
                    "metadata": {}
                },
                "time": {"created": 3050, "ran": 3100, "completed": 3150}
            }]
        })
        .to_string();
        let schema = format!(
            "{}{}{}{}{}",
            crate::opencode::testdb::SCHEMA,
            crate::opencode::testdb::session(
                "ses_dup1",
                None,
                "/w/r",
                1000,
                4000,
                None,
                Some(2000),
                Some(4000),
                None,
            ),
            crate::opencode::testdb::message(
                "msg_1",
                "ses_dup1",
                "user",
                10,
                1000,
                1000,
                r#"{"time":{"created":1000},"text":"run two","files":[],"agents":[]}"#,
            ),
            crate::opencode::testdb::message(
                "msg_2",
                "ses_dup1",
                "assistant",
                20,
                2000,
                2200,
                &inline_msg_a,
            ),
            crate::opencode::testdb::message(
                "msg_3",
                "ses_dup1",
                "assistant",
                30,
                3000,
                3200,
                &inline_msg_b,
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

        let db = SqliteCliDb::new(db_file.clone());
        let s = sync("ses_dup1", &db_file, &mdir, &db, 5000);
        let p = s.path.unwrap();
        let items = parse_mirror(&p);
        let calls: Vec<_> = items
            .iter()
            .filter_map(|i| match &i.kind {
                ItemKind::ToolChips(chips) => Some(chips.iter().flat_map(|c| &c.calls)),
                _ => None,
            })
            .flatten()
            .collect();
        assert_eq!(calls.len(), 2, "both tool calls must remain: {items:?}");
        assert_ne!(calls[0].id, calls[1].id, "call ids must not collide");
        assert_eq!(calls[0].output.as_deref(), Some("out one"));
        assert_eq!(calls[1].output.as_deref(), Some("out two"));
    }
}
