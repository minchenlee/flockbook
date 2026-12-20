//! `history` and `history-show`: the conversations Claude Code and Codex kept on this computer, for the History
//! screen. `history` lists them newest first (the agent, its id, the folder it ran in, the first thing the person
//! wrote, when it last changed, and the command that takes it up again). `history-show` reads one log's messages.
//! Files are only read; nothing goes to an agent and nothing is asked on a network.

use crate::protocol::JsonLines;
use crate::tail;
use herdr_core::model::ItemKind;
use serde_json::{json, Value};
use std::collections::HashMap;
use std::io::{BufRead, BufReader, Read, Seek, SeekFrom};
use std::path::{Path, PathBuf};
use std::time::SystemTime;

/// What `history` says while the setting is off.
pub const HISTORY_OFF: &str = "History is off. To change it: Flockbook settings, History: On.";
pub const DEFAULT_LIMIT: usize = 200;
pub const MAX_LIMIT: usize = 1000;
/// How much of a log's start is read for its folder and first message.
const HEAD_BYTES: u64 = 256 * 1024;
const TITLE_CHARS: usize = 160;
/// How much of a Claude Code log's end is read for the name the conversation was given later.
const NAME_TAIL_BYTES: u64 = 64 * 1024;
/// Blocks an agent's own wrapper puts in a message: never what the person wrote.
const NOISE_TAGS: &[&str] = &[
    "command-name", "command-message", "command-args", "local-command-stdout", "local-command-stderr", "local-command-caveat", "system-reminder",
    "environment_context", "user_instructions", "INSTRUCTIONS", "task-notification", "user-prompt-submit-hook", "turn_aborted", "bash-input", "bash-stdout", "bash-stderr",
];
/// `history-show`: the messages given, at most, and the length a message is cut at.
pub const SHOW_ITEMS: usize = 60;
const SHOW_CHARS: usize = 4000;

fn ms(t: SystemTime) -> i64 {
    t.duration_since(SystemTime::UNIX_EPOCH).map(|d| d.as_millis() as i64).unwrap_or(0)
}

/// Regular `.jsonl` files right in `dir` (links are not followed) that `keep` takes, with their change time.
fn logs(dir: &Path, keep: impl Fn(&str) -> bool) -> Vec<(PathBuf, SystemTime)> {
    let Ok(rd) = std::fs::read_dir(dir) else { return vec![] };
    rd.filter_map(|e| e.ok())
        .filter(|e| e.file_name().to_str().is_some_and(|n| n.ends_with(".jsonl") && keep(n)))
        .filter_map(|e| {
            let m = std::fs::symlink_metadata(e.path()).ok()?;
            if !m.file_type().is_file() {
                return None;
            }
            Some((e.path(), m.modified().ok()?))
        })
        .collect()
}

fn dirs(dir: &Path) -> Vec<PathBuf> {
    let Ok(rd) = std::fs::read_dir(dir) else { return vec![] };
    rd.filter_map(|e| e.ok()).map(|e| e.path()).filter(|p| std::fs::symlink_metadata(p).is_ok_and(|m| m.file_type().is_dir())).collect()
}

/// The first lines of a log, up to `HEAD_BYTES`, each parsed as JSON (a line that is not JSON is skipped).
fn head(path: &Path) -> Vec<Value> {
    let Ok(f) = std::fs::File::open(path) else { return vec![] };
    BufReader::new(f.take(HEAD_BYTES)).lines().map_while(Result::ok).filter_map(|l| serde_json::from_str(&l).ok()).collect()
}

/// One line for a title: the first line with text, without what an agent's own wrapper put in (`<...>` blocks,
/// "Caveat:" notes), cut at `TITLE_CHARS`. None when nothing is left.
pub fn title(text: &str) -> Option<String> {
    let cleaned = without_noise(text);
    let t = cleaned.trim();
    if t.is_empty() || t.starts_with("Caveat:") || t.starts_with("[Request interrupted") || t.starts_with("# AGENTS.md instructions") {
        return None;
    }
    // A message another program wrapped (a relayed message, a wake): the words inside its tags.
    let inner = if t.starts_with('<') { untagged(t) } else { t.to_string() };
    let line = inner.lines().map(str::trim).find(|l| !l.is_empty())?;
    let mut s: String = line.chars().take(TITLE_CHARS).collect();
    if line.chars().count() > TITLE_CHARS {
        s.push('…');
    }
    Some(s)
}

/// `text` without the wrapper's own blocks (`NOISE_TAGS`), each from its opening tag to its closing one (to the end
/// when it is not closed).
fn without_noise(text: &str) -> String {
    let mut s = text.to_string();
    for tag in NOISE_TAGS {
        let (open, close) = (format!("<{tag}"), format!("</{tag}>"));
        let mut from = 0;
        while let Some(i) = s[from..].find(&open).map(|i| i + from) {
            // "<command-name" must not take "<command-names>".
            if !s[i + open.len()..].starts_with(['>', ' ', '\n', '/']) {
                from = i + open.len();
                continue;
            }
            let end = s[i..].find(&close).map(|j| i + j + close.len()).unwrap_or(s.len());
            s.replace_range(i..end, "\n");
            from = i;
        }
    }
    s
}

/// `text` with every `<...>` tag taken out (a line break in its place).
fn untagged(text: &str) -> String {
    let mut out = String::new();
    let mut inside = false;
    for c in text.chars() {
        match c {
            '<' => inside = true,
            '>' if inside => {
                inside = false;
                out.push('\n');
            }
            _ if !inside => out.push(c),
            _ => {}
        }
    }
    out
}

/// The name a Claude Code conversation was given: the last `custom-title` line (the person's `/rename`), else the
/// last `ai-title` line (Claude Code's own), in the log's start (`lines`) or its end.
fn claude_name(path: &Path, lines: &[Value]) -> Option<String> {
    let mut tail = vec![];
    if let Ok(mut f) = std::fs::File::open(path) {
        let len = f.metadata().map(|m| m.len()).unwrap_or(0);
        if len > HEAD_BYTES && f.seek(SeekFrom::Start(len.saturating_sub(NAME_TAIL_BYTES))).is_ok() {
            // The first line may be cut: it is not JSON then, and skipped.
            tail = BufReader::new(f).lines().map_while(Result::ok).filter_map(|l| serde_json::from_str::<Value>(&l).ok()).collect();
        }
    }
    let named = |kind: &str, key: &str| {
        lines.iter().chain(tail.iter()).filter(|l| l.get("type").and_then(Value::as_str) == Some(kind))
            .filter_map(|l| l.get(key).or_else(|| l.get("title")).and_then(Value::as_str)).filter_map(title).next_back()
    };
    named("custom-title", "customTitle").or_else(|| named("ai-title", "aiTitle"))
}

/// The text of a message's `content`: a string, or the `text` parts of a list.
fn content_text(c: Option<&Value>) -> Vec<String> {
    match c {
        Some(Value::String(s)) => vec![s.clone()],
        Some(Value::Array(a)) => a.iter().filter_map(|p| p.get("text").and_then(Value::as_str).map(String::from)).collect(),
        _ => vec![],
    }
}

#[derive(Debug, Clone, PartialEq)]
pub struct Session {
    pub agent: &'static str,
    pub id: String,
    pub cwd: Option<String>,
    pub title: Option<String>,
    pub at: i64,
    pub path: PathBuf,
}

/// A Claude Code log's folder and first message. A log of a side agent (`isSidechain`) is not a conversation.
fn claude_session(path: &Path, at: SystemTime) -> Option<Session> {
    let id = path.file_stem()?.to_str()?.to_string();
    let lines = head(path);
    if lines.is_empty() || lines.iter().any(|l| l.get("isSidechain").and_then(Value::as_bool) == Some(true)) {
        return None;
    }
    let cwd = lines.iter().find_map(|l| l.get("cwd").and_then(Value::as_str)).map(String::from);
    let title = claude_name(path, &lines).or_else(|| {
        lines
            .iter()
            .filter(|l| l.get("type").and_then(Value::as_str) == Some("user") && l.get("isMeta").and_then(Value::as_bool) != Some(true))
            .flat_map(|l| content_text(l.get("message").and_then(|m| m.get("content"))))
            .find_map(|t| title(&t))
    });
    Some(Session { agent: "claude", id, cwd, title, at: ms(at), path: path.to_path_buf() })
}

/// A Codex rollout's id and folder (its first line, `session_meta`) and first message.
fn codex_session(path: &Path, at: SystemTime) -> Option<Session> {
    let lines = head(path);
    let meta = lines.iter().find(|l| l.get("type").and_then(Value::as_str) == Some("session_meta"))?.get("payload")?;
    let id = meta.get("id").and_then(Value::as_str)?.to_string();
    let cwd = meta.get("cwd").and_then(Value::as_str).map(String::from);
    let title = lines
        .iter()
        .filter_map(|l| l.get("payload"))
        .filter(|p| p.get("type").and_then(Value::as_str) == Some("message") && p.get("role").and_then(Value::as_str) == Some("user"))
        .flat_map(|p| content_text(p.get("content")))
        .find_map(|t| title(&t));
    Some(Session { agent: "codex", id, cwd, title, at: ms(at), path: path.to_path_buf() })
}

fn codex_logs(sessions: &Path) -> Vec<(PathBuf, SystemTime)> {
    dirs(sessions).iter().flat_map(|y| dirs(y)).flat_map(|m| dirs(&m)).flat_map(|d| logs(&d, |n| n.starts_with("rollout-"))).collect()
}

/// How much of a log's end `--query` reads (the newest messages); a longer log's start is not searched.
pub const QUERY_BYTES: u64 = 32 << 20;
const MATCH_CHARS: usize = 140;

/// The typed words, case ignored.
pub fn words_of(query: &str) -> Vec<String> {
    query.split_whitespace().map(str::to_lowercase).collect()
}

/// The text of one log line that is a message the person wrote or the agent answered (not a tool's output, not
/// what an agent's wrapper put in); None for other lines.
fn message_text(agent: &str, v: &Value) -> Option<String> {
    let parts = if agent == "claude" {
        let kind = v.get("type").and_then(Value::as_str)?;
        if !(kind == "user" || kind == "assistant") || v.get("isMeta").and_then(Value::as_bool) == Some(true) {
            return None;
        }
        content_text(v.get("message").and_then(|m| m.get("content")))
    } else {
        let p = v.get("payload")?;
        if p.get("type").and_then(Value::as_str) != Some("message") || !matches!(p.get("role").and_then(Value::as_str), Some("user" | "assistant")) {
            return None;
        }
        content_text(p.get("content"))
    };
    let t = without_noise(&parts.join("\n"));
    (!t.trim().is_empty()).then_some(t)
}

/// A line of `text` around `at` (a byte offset), at most `MATCH_CHARS`, with "…" where it was cut.
fn around(text: &str, at: usize) -> String {
    let start = text[..at].rfind('\n').map(|i| i + 1).unwrap_or(0);
    let end = text[at..].find('\n').map(|i| at + i).unwrap_or(text.len());
    let line = &text[start..end];
    let rel = line[..at - start].chars().count();
    let chars: Vec<char> = line.chars().collect();
    let from = rel.saturating_sub(MATCH_CHARS / 3);
    let to = (from + MATCH_CHARS).min(chars.len());
    let from = to.saturating_sub(MATCH_CHARS).min(from);
    let mut s: String = chars[from..to].iter().collect::<String>().trim().to_string();
    if from > 0 {
        s.insert(0, '…');
    }
    if to < chars.len() {
        s.push('…');
    }
    s
}

/// Whether every word is in the session's title, folder, id or agent name, or in its messages. Some(None): the
/// words are all in the first four; Some(Some(line)): the messages were needed, and `line` is where the first of
/// those words is. None: some word is in neither.
pub fn search(s: &Session, words: &[String]) -> Option<Option<String>> {
    search_in(s, words, QUERY_BYTES)
}

/// `search`, reading at most the last `max` bytes of the log.
fn search_in(s: &Session, words: &[String], max: u64) -> Option<Option<String>> {
    let name = if s.agent == "claude" { "claude code" } else { s.agent };
    let hay = format!("{} {} {} {name}", s.title.as_deref().unwrap_or(""), s.cwd.as_deref().unwrap_or(""), s.id).to_lowercase();
    let mut left: Vec<&String> = words.iter().filter(|w| !hay.contains(w.as_str())).collect();
    if left.is_empty() {
        return Some(None);
    }
    let mut f = std::fs::File::open(&s.path).ok()?;
    let len = f.metadata().ok()?.len();
    let cut = len > max;
    if cut {
        f.seek(SeekFrom::Start(len - max)).ok()?;
    }
    let mut r = BufReader::new(f);
    // Started inside a line (maybe inside a character): that part is skipped as bytes, before any text is read.
    if cut {
        r.read_until(b'\n', &mut Vec::new()).ok()?;
    }
    // Words with a quote or a backslash are written escaped in the log: no quick look at the raw line for them.
    let raw_ok = left.iter().all(|w| !w.contains(['"', '\\']));
    let mut first: Option<String> = None;
    let mut low: Vec<u8> = Vec::new();
    // A line that is not UTF-8 is skipped and the rest are still searched; a read error ends the search.
    for b in r.split(b'\n').map_while(Result::ok) {
        // A quick look at the raw bytes, A-Z made a-z (no copy of the line as text, so a long log is read fast).
        if raw_ok {
            low.clear();
            low.extend(b.iter().map(u8::to_ascii_lowercase));
            if !left.iter().any(|w| memchr::memmem::find(&low, w.as_bytes()).is_some()) {
                continue;
            }
        }
        let Ok(l) = String::from_utf8(b) else { continue };
        let Ok(v) = serde_json::from_str::<Value>(&l) else { continue };
        let Some(text) = message_text(s.agent, &v) else { continue };
        let low = text.to_lowercase();
        left.retain(|w| match low.find(w.as_str()) {
            Some(i) => {
                // The offset in the lowercased text is the same in the text when lowercasing kept the lengths.
                if first.is_none() {
                    first = Some(if low.len() == text.len() && text.is_char_boundary(i) { around(&text, i) } else { around(&low, i) });
                }
                false
            }
            None => true,
        });
        if left.is_empty() {
            return Some(first);
        }
    }
    None
}

/// The conversations under Claude Code's `projects` folder and Codex's `sessions` folder, newest first, at most
/// `limit`. `folder`: only those that ran in that folder. Only the newest logs are opened: three times `limit`
/// with a folder (most are other folders'), else `limit` and a few more for the ones left out.
pub fn list(claude_projects: &Path, codex_sessions: &Path, folder: Option<&str>, limit: usize) -> Vec<Session> {
    list_matching(claude_projects, codex_sessions, folder, limit, &[]).into_iter().map(|(s, _)| s).collect()
}

/// `list` with typed words (`words_of`): every log is looked at, not only the newest, and each session comes with
/// the line of its messages that matched (None when the title, folder, id or agent name had all the words).
pub fn list_matching(claude_projects: &Path, codex_sessions: &Path, folder: Option<&str>, limit: usize, words: &[String]) -> Vec<(Session, Option<String>)> {
    let mut files: Vec<(&'static str, PathBuf, SystemTime)> = dirs(claude_projects).iter().flat_map(|d| logs(d, |_| true)).map(|(p, t)| ("claude", p, t)).collect();
    files.extend(codex_logs(codex_sessions).into_iter().map(|(p, t)| ("codex", p, t)));
    files.sort_by(|a, b| b.2.cmp(&a.2).then_with(|| a.1.cmp(&b.1)));
    let folder = folder.map(|f| f.trim_end_matches('/'));
    let budget = if !words.is_empty() { usize::MAX } else if folder.is_some() { limit * 3 + 50 } else { limit + 50 };
    let mut out = vec![];
    for (agent, path, at) in files.into_iter().take(budget) {
        let s = if agent == "claude" { claude_session(&path, at) } else { codex_session(&path, at) };
        let Some(s) = s else { continue };
        if folder.is_some_and(|f| s.cwd.as_deref().map(|c| c.trim_end_matches('/')) != Some(f)) {
            continue;
        }
        let hit = if words.is_empty() {
            None
        } else {
            match search(&s, words) {
                Some(hit) => hit,
                None => continue,
            }
        };
        out.push((s, hit));
        if out.len() >= limit {
            break;
        }
    }
    out
}

/// An id that is safe as one word of a command: letters, digits, `-` and `_`.
fn plain(id: &str) -> bool {
    !id.is_empty() && id.len() <= 128 && id.bytes().all(|b| b.is_ascii_alphanumeric() || b == b'-' || b == b'_')
}

/// The command that takes a conversation up again, and the one that starts a new one from it (Claude Code only).
pub fn commands(s: &Session) -> (Option<Vec<String>>, Option<Vec<String>>) {
    if !plain(&s.id) {
        return (None, None);
    }
    let v = |a: &[&str]| Some(a.iter().map(|x| x.to_string()).collect::<Vec<_>>());
    match s.agent {
        "claude" => (v(&["claude", "--resume", &s.id]), v(&["claude", "--resume", &s.id, "--fork-session"])),
        "codex" => (v(&["codex", "resume", &s.id]), None),
        _ => (None, None),
    }
}

fn roots(env: &HashMap<String, String>) -> (PathBuf, PathBuf) {
    let home = herdr_core::hc::session::home_dir(env);
    (herdr_core::session_log::default_dir_in("claude", env, Path::new(&home)), herdr_core::session_log::default_dir_in("codex", env, Path::new(&home)))
}

/// `query`: only the sessions with every word in their title, folder, id, agent name or messages (`search`),
/// each with `match`, the line of its messages where a word is (null when the messages were not needed).
pub fn run(env: &HashMap<String, String>, folder: Option<&str>, limit: usize, query: Option<&str>, out: &mut JsonLines) {
    let (claude, codex) = roots(env);
    let words = query.map(words_of).unwrap_or_default();
    for (s, hit) in list_matching(&claude, &codex, folder, limit.clamp(1, MAX_LIMIT), &words) {
        let (resume, fork) = commands(&s);
        let mut line = json!({"type": "session", "agent": s.agent, "id": s.id, "cwd": s.cwd, "title": s.title, "at": s.at,
            "path": s.path.to_str(), "resume": resume, "fork": fork});
        if !words.is_empty() {
            line["match"] = json!(hit);
        }
        out.emit_value(line);
    }
}

/// Whether `path` is a log `history` could have listed: a regular `.jsonl` file whose real place is inside one of
/// the two folders. Returns the agent and the real path.
pub fn listed(path: &Path, claude_projects: &Path, codex_sessions: &Path) -> Option<(&'static str, PathBuf)> {
    let real = std::fs::canonicalize(path).ok()?;
    if real.extension().and_then(|e| e.to_str()) != Some("jsonl") || !real.is_file() {
        return None;
    }
    let inside = |root: &Path| std::fs::canonicalize(root).is_ok_and(|r| real.starts_with(r));
    if inside(claude_projects) {
        Some(("claude", real))
    } else if inside(codex_sessions) {
        Some(("codex", real))
    } else {
        None
    }
}

fn cut(s: &str) -> String {
    if s.chars().count() <= SHOW_CHARS {
        return s.to_string();
    }
    let mut t: String = s.chars().take(SHOW_CHARS).collect();
    t.push('…');
    t
}

/// The last messages of a log, oldest first: what the person wrote and what the agent answered (its tool calls
/// are counted, not shown). Err: why the log is not read.
pub fn show(env: &HashMap<String, String>, path: &Path, out: &mut JsonLines) -> Result<(), &'static str> {
    let (claude, codex) = roots(env);
    let Some((agent, real)) = listed(path, &claude, &codex) else { return Err("Not a conversation log of Claude Code or Codex on this computer.") };
    let Ok((_, items)) = tail::read_last(&real, tail::items_of) else { return Err("The log could not be read.") };
    let mut turns: Vec<Value> = vec![];
    let mut tools = 0usize;
    for it in &items {
        let at = it.timestamp.map(|t| (t * 1000.0) as i64);
        match &it.kind {
            ItemKind::UserText(s) => turns.push(json!({"type": "turn", "role": "user", "text": cut(s), "at": at})),
            ItemKind::AssistantText(s) => turns.push(json!({"type": "turn", "role": "assistant", "text": cut(s), "at": at, "tools": std::mem::take(&mut tools)})),
            ItemKind::ToolChips(chips) => tools += chips.iter().map(|c| c.calls.len()).sum::<usize>(),
            _ => {}
        }
    }
    let skipped = turns.len().saturating_sub(SHOW_ITEMS);
    out.emit_value(json!({"type": "shown", "agent": agent, "earlier": skipped > 0}));
    for t in turns.into_iter().skip(skipped) {
        out.emit_value(t);
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn titles() {
        assert_eq!(title("  Fix the login flow\nand more"), Some("Fix the login flow".into()));
        assert_eq!(title("<command-name>/clear</command-name>"), None);
        assert_eq!(title("Caveat: The messages below were generated"), None);
        assert_eq!(title("   "), None);
        assert_eq!(title("<system-reminder>be kind</system-reminder>\n\nFix the tests"), Some("Fix the tests".into()), "the wrapper's block goes, the words stay");
        assert_eq!(title("<environment_context>\n<cwd>/w</cwd>\n</environment_context>"), None);
        assert_eq!(title("# AGENTS.md instructions for /w/app\n\n<INSTRUCTIONS>be brief</INSTRUCTIONS>"), None, "Codex's copy of AGENTS.md is not what the person wrote");
        assert_eq!(
            title("<wake reason=\"mention\">\n  <thread ts=\"c1\">\n    <message from=\"human\">can you add a test?</message>\n  </thread>\n</wake>"),
            Some("can you add a test?".into()),
            "a relayed message: the words inside its tags"
        );
        assert_eq!(title("<command-names>x</command-names> hello"), Some("x".into()), "only the wrapper's own tags are noise");
        assert_eq!(title("if a < b then"), Some("if a < b then".into()));
        let long = "x".repeat(300);
        assert_eq!(title(&long).map(|t| t.chars().count()), Some(TITLE_CHARS + 1));
    }

    #[test]
    fn a_search_that_starts_inside_a_character_still_reads_the_rest() {
        let d = tempfile::tempdir().unwrap();
        let path = d.path().join("s.jsonl");
        let first = serde_json::json!({"type": "user", "message": {"content": "日本語のテキスト"}}).to_string();
        let second = serde_json::json!({"type": "assistant", "message": {"content": [{"type": "text", "text": "the ORM is slow"}]}}).to_string();
        std::fs::write(&path, format!("{first}\n{second}\n")).unwrap();
        let s = Session { agent: "claude", id: "x".into(), cwd: None, title: None, at: 0, path: path.clone() };
        // Start two bytes into the first line's last character: that line is skipped, the next one found.
        let max = (second.len() + 1 + "テキスト\"}}".len() - 1) as u64;
        assert_eq!(search_in(&s, &words_of("orm"), max), Some(Some("the ORM is slow".into())));
        assert_eq!(search_in(&s, &words_of("テキスト"), max), None, "the cut line is not read");
    }

    #[test]
    fn the_commands() {
        let s = |agent: &'static str, id: &str| Session { agent, id: id.into(), cwd: None, title: None, at: 0, path: PathBuf::new() };
        let (r, f) = commands(&s("claude", "abc-123"));
        assert_eq!(r.map(|v| v.join(" ")), Some("claude --resume abc-123".into()));
        assert_eq!(f.map(|v| v.join(" ")), Some("claude --resume abc-123 --fork-session".into()));
        let (r, f) = commands(&s("codex", "0199-aa"));
        assert_eq!((r.map(|v| v.join(" ")), f), (Some("codex resume 0199-aa".into()), None));
        assert_eq!(commands(&s("claude", "a; rm -rf ~")), (None, None), "an id that is not one plain word gets no command");
    }
}
