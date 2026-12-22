//! `history` and `history-show`: the conversations Claude Code and Codex kept on this computer, for the History
//! screen. `history` lists them newest first (the agent, its id, the folder it ran in, the first thing the person
//! wrote, when it last changed, and the command that takes it up again). `history-show` reads one log's messages.
//! Files are only read; nothing goes to an agent and nothing is asked on a network.

use crate::histindex::{Index, Known, Stamp};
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

/// A log on disk.
pub struct Log {
    pub agent: &'static str,
    pub path: PathBuf,
    /// When it last changed.
    pub at: SystemTime,
    pub stamp: Stamp,
}

/// Regular `.jsonl` files right in `dir` (links are not followed) that `keep` takes.
fn logs(agent: &'static str, dir: &Path, keep: impl Fn(&str) -> bool) -> Vec<Log> {
    let Ok(rd) = std::fs::read_dir(dir) else { return vec![] };
    rd.filter_map(|e| e.ok())
        .filter(|e| e.file_name().to_str().is_some_and(|n| n.ends_with(".jsonl") && keep(n)))
        .filter_map(|e| {
            // Of the entry itself, not of what a link names.
            let m = e.metadata().ok()?;
            if !m.file_type().is_file() {
                return None;
            }
            Some(Log { agent, path: e.path(), at: m.modified().ok()?, stamp: Stamp::of(&m)? })
        })
        .collect()
}

fn dirs(dir: &Path) -> Vec<PathBuf> {
    let Ok(rd) = std::fs::read_dir(dir) else { return vec![] };
    rd.filter_map(|e| e.ok()).filter(|e| e.file_type().is_ok_and(|t| t.is_dir())).map(|e| e.path()).collect()
}

/// The first lines of a log, up to `HEAD_BYTES`, as text.
fn head_lines(path: &Path) -> Vec<String> {
    let Ok(f) = std::fs::File::open(path) else { return vec![] };
    BufReader::new(f.take(HEAD_BYTES)).lines().map_while(Result::ok).collect()
}

/// `head_lines`, each parsed as JSON (a line that is not JSON is skipped).
fn head(path: &Path) -> Vec<Value> {
    head_lines(path).iter().filter_map(|l| serde_json::from_str(l).ok()).collect()
}

/// The whole lines in the last `max` bytes of a file, as bytes, and where they start. A line the cut falls in (maybe
/// inside a character) is left out before any text is read.
fn tail_bytes(path: &Path, max: u64) -> std::io::Result<(Vec<u8>, u64)> {
    let mut f = std::fs::File::open(path)?;
    let from = f.metadata()?.len().saturating_sub(max);
    f.seek(SeekFrom::Start(from))?;
    let mut data = Vec::new();
    f.take(max).read_to_end(&mut data)?;
    if from == 0 {
        return Ok((data, 0));
    }
    let cut = memchr::memchr(b'\n', &data).map_or(data.len(), |i| i + 1);
    data.drain(..cut);
    Ok((data, from + cut as u64))
}

/// One line for a title: the first line with text, without what an agent's own wrapper put in (`<...>` blocks,
/// "Caveat:" notes), cut at `TITLE_CHARS`. None when nothing is left.
pub fn title(text: &str) -> Option<String> {
    // "&lt;!-- reply --&gt;": a message that was written escaped reads as the tags it stands for.
    let cleaned = without_noise(&entities(text));
    let t = cleaned.trim();
    if t.is_empty() || t.starts_with("Caveat:") || t.starts_with("[Request interrupted") || t.starts_with("# AGENTS.md instructions") {
        return None;
    }
    // A message another program wrapped (a relayed message, a wake): the words inside its tags.
    let inner = if t.starts_with('<') { untagged(t) } else { t.to_string() };
    let line = inner.lines().map(plain_line).find(|l| !l.is_empty())?;
    let mut s: String = line.chars().take(TITLE_CHARS).collect();
    if line.chars().count() > TITLE_CHARS {
        s.push('…');
    }
    Some(s)
}

/// `text` with HTML's character references read: `&lt;` is `<`, `&amp;` is `&`, `&#39;` and `&#x27;` are `'`.
/// One that is not known stays as it is.
pub fn entities(text: &str) -> String {
    if !text.contains('&') {
        return text.to_string();
    }
    let mut out = String::with_capacity(text.len());
    let mut rest = text;
    while let Some(i) = rest.find('&') {
        out.push_str(&rest[..i]);
        rest = &rest[i..];
        let end = rest[1..].find(|c: char| !(c.is_ascii_alphanumeric() || c == '#')).map(|j| j + 1);
        let named = end.filter(|&j| rest[j..].starts_with(';')).and_then(|j| {
            let name = &rest[1..j];
            let c = match name {
                "lt" => Some('<'),
                "gt" => Some('>'),
                "amp" => Some('&'),
                "quot" => Some('"'),
                "apos" => Some('\''),
                "nbsp" => Some(' '),
                _ if name.starts_with("#x") || name.starts_with("#X") => u32::from_str_radix(&name[2..], 16).ok().and_then(char::from_u32),
                _ if name.starts_with('#') => name[1..].parse::<u32>().ok().and_then(char::from_u32),
                _ => None,
            };
            c.map(|c| (c, j + 1))
        });
        match named {
            Some((c, len)) => {
                out.push(c);
                rest = &rest[len..];
            }
            None => {
                out.push('&');
                rest = &rest[1..];
            }
        }
    }
    out.push_str(rest);
    out
}

/// One line as plain words: Markdown's marks taken out (a heading's `#`, a quote's `>`, a list's `-` or `1.`,
/// `**`, `~~`, backticks, a link's address), spaces made single, trimmed. `_` stays: names like `__init__` keep it.
pub fn plain_line(line: &str) -> String {
    let mut t = line.trim();
    loop {
        let before = t;
        // A heading's `#`s only with a space after them: "#12" is a pull request.
        let hashes = t.bytes().take_while(|&b| b == b'#').count();
        if hashes > 0 && hashes <= 6 && t[hashes..].starts_with(' ') {
            t = t[hashes..].trim_start();
        }
        for mark in ["- [ ] ", "- [x] ", "> ", "- ", "* ", "+ "] {
            if let Some(r) = t.strip_prefix(mark) {
                t = r.trim_start();
                break;
            }
        }
        if t == ">" || t == "-" || t == "*" {
            t = "";
        }
        let digits = t.bytes().take_while(u8::is_ascii_digit).count();
        if digits > 0 && digits < 4 && t[digits..].starts_with(". ") {
            t = t[digits + 2..].trim_start();
        }
        if t == before {
            break;
        }
    }
    let mut s = t.replace("**", "").replace("~~", "").replace('`', "");
    // [words](address): the words.
    while let Some(i) = s.find("](") {
        let Some(open) = s[..i].rfind('[') else { break };
        let Some(close) = s[i + 2..].find(')').map(|j| i + 2 + j) else { break };
        s = format!("{}{}{}", &s[..open], &s[open + 1..i], &s[close + 1..]);
    }
    s.split_whitespace().collect::<Vec<_>>().join(" ")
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

/// The lines that name a conversation: `custom-title` (the person's `/rename`) and `ai-title` (Claude Code's own).
fn names_it(line: &str) -> bool {
    line.contains("-title\"")
}

/// The name a Claude Code conversation was given: the last `custom-title` line, else the last `ai-title` line, in the
/// log's start (`lines`) or its end.
fn claude_name(path: &Path, lines: &[Value]) -> Option<String> {
    let mut tail = vec![];
    if std::fs::metadata(path).is_ok_and(|m| m.len() > HEAD_BYTES) {
        if let Ok((data, _)) = tail_bytes(path, NAME_TAIL_BYTES) {
            tail = data.split(|&b| b == b'\n').filter_map(|l| std::str::from_utf8(l).ok()).filter(|l| names_it(l)).filter_map(|l| serde_json::from_str::<Value>(l).ok()).collect();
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
    /// Run with no one at it (`claude -p`, the Agent SDK, `codex exec`): the History screen folds these together.
    pub auto: bool,
    /// The git branch it ran on, as the agent wrote it.
    pub branch: Option<String>,
}

/// A Claude Code log's folder and first message. A log of a side agent (`isSidechain`) is not a conversation.
/// A line is parsed only when it can still say something new: a list opens hundreds of logs, and most of a log's
/// start is tool output.
fn claude_session(path: &Path, at: SystemTime) -> Option<Session> {
    let id = path.file_stem()?.to_str()?.to_string();
    let (mut any, mut cwd, mut entry, mut branch, mut first) = (false, None::<String>, None::<String>, None::<String>, None::<String>);
    let mut names = vec![];
    for line in head_lines(path) {
        let new = |known: bool, key: &str| !known && line.contains(key);
        let side = line.contains("isSidechain") && !line.contains("\"isSidechain\":false");
        if any && !side && !names_it(&line) && !new(cwd.is_some(), "\"cwd\"") && !new(entry.is_some(), "\"entrypoint\"")
            && !new(branch.is_some(), "\"gitBranch\"") && !new(first.is_some(), "\"user\"") {
            continue;
        }
        let Ok(l) = serde_json::from_str::<Value>(&line) else { continue };
        any = true;
        if l.get("isSidechain").and_then(Value::as_bool) == Some(true) {
            return None;
        }
        let text = |key: &str| l.get(key).and_then(Value::as_str);
        cwd = cwd.or_else(|| text("cwd").map(String::from));
        entry = entry.or_else(|| text("entrypoint").map(String::from));
        branch = branch.or_else(|| text("gitBranch").filter(|b| !b.is_empty() && *b != "HEAD").map(String::from));
        if first.is_none() && text("type") == Some("user") && l.get("isMeta").and_then(Value::as_bool) != Some(true) {
            first = content_text(l.get("message").and_then(|m| m.get("content"))).iter().find_map(|t| title(t));
        }
        if names_it(&line) {
            names.push(l);
        }
    }
    if !any {
        return None;
    }
    // Claude Code writes `entrypoint` "cli" for a person at the terminal, "sdk-…" for `-p` and the Agent SDK.
    let auto = entry.is_some_and(|e| e.starts_with("sdk"));
    let title = claude_name(path, &names).or(first);
    Some(Session { agent: "claude", id, cwd, title, at: ms(at), path: path.to_path_buf(), auto, branch })
}

/// A Codex rollout's id and folder (its first line, `session_meta`) and first message.
fn codex_session(path: &Path, at: SystemTime) -> Option<Session> {
    let (mut meta, mut first) = (None::<Value>, None::<String>);
    for line in head_lines(path) {
        if meta.is_some() && first.is_some() {
            break;
        }
        if !(meta.is_none() && line.contains("\"session_meta\"") || first.is_none() && line.contains("\"user\"")) {
            continue;
        }
        let Ok(mut l) = serde_json::from_str::<Value>(&line) else { continue };
        if meta.is_none() && l.get("type").and_then(Value::as_str) == Some("session_meta") {
            meta = Some(l.get_mut("payload")?.take());
            continue;
        }
        let Some(p) = l.get("payload") else { continue };
        if first.is_none() && p.get("type").and_then(Value::as_str) == Some("message") && p.get("role").and_then(Value::as_str) == Some("user") {
            first = content_text(p.get("content")).iter().find_map(|t| title(t));
        }
    }
    let meta = meta?;
    let id = meta.get("id").and_then(Value::as_str)?.to_string();
    let cwd = meta.get("cwd").and_then(Value::as_str).map(String::from);
    // `codex exec` writes `originator` "codex_exec" (or "codex-exec") and `source` "exec"; the TUI "codex-tui" and "cli".
    let auto = meta.get("originator").and_then(Value::as_str).is_some_and(|o| o.contains("exec")) || meta.get("source").and_then(Value::as_str) == Some("exec");
    let branch = meta.get("git").and_then(|g| g.get("branch")).and_then(Value::as_str).filter(|b| !b.is_empty() && *b != "HEAD").map(String::from);
    Some(Session { agent: "codex", id, cwd, title: first, at: ms(at), path: path.to_path_buf(), auto, branch })
}

/// A log's session, read from the log. None: it is not a conversation.
pub fn session_of(agent: &str, path: &Path, at: SystemTime) -> Option<Session> {
    if agent == "claude" { claude_session(path, at) } else { codex_session(path, at) }
}

/// How much of a log's end `--query` reads (the newest messages); a longer log's start is not searched.
pub const QUERY_BYTES: u64 = 32 << 20;
const MATCH_CHARS: usize = 140;

/// The typed words, case ignored.
pub fn words_of(query: &str) -> Vec<String> {
    query.split_whitespace().map(str::to_lowercase).collect()
}

/// Where typed words may stand in a log's raw bytes, case ignored in every alphabet ("Привет", "Élan"): found this
/// way first, so only lines that can have one are read as JSON. It may find more than the words (a tool's output);
/// what it finds is then looked at as text. None: a pattern that cannot be made (a very long word).
fn raw_pattern(words: &[&String]) -> Option<regex::bytes::Regex> {
    let forms: Vec<String> = words
        .iter()
        // JSON puts a backslash before a quote or a backslash.
        .map(|w| regex::escape(&w.replace('\\', "\\\\").replace('"', "\\\"")))
        // "İ" in lower case is two characters, which no case rule of a pattern turns back into one.
        .map(|w| w.replace("i\u{307}", "(?:i\u{307}|\u{130})"))
        .collect();
    regex::bytes::RegexBuilder::new(&forms.join("|")).case_insensitive(true).build().ok()
}

/// The lines of `data` that `re` finds something in: each line's start and its bytes, without the newline.
fn lines_with<'a>(data: &'a [u8], re: &'a regex::bytes::Regex) -> impl Iterator<Item = (usize, &'a [u8])> {
    let mut from = 0;
    std::iter::from_fn(move || {
        let at = re.find_at(data, from.min(data.len()))?.start();
        if from >= data.len() {
            return None;
        }
        let start = memchr::memrchr(b'\n', &data[..at]).map_or(0, |i| i + 1);
        let end = memchr::memchr(b'\n', &data[at..]).map_or(data.len(), |i| at + i);
        from = end + 1;
        Some((start, &data[start..end]))
    })
}

/// False: `message_text` gives nothing for this line, seen without reading it as JSON (most of a log is tool output).
pub fn may_be_message(agent: &str, line: &str) -> bool {
    if agent != "claude" {
        return line.contains("\"message\"");
    }
    // A user line whose content is a tool's result, with no text beside it.
    let result = line.contains("\"content\":[{\"tool_use_id\"") || line.contains("\"content\":[{\"type\":\"tool_result\"");
    !result || line.contains("\"text\"")
}

/// The text of one log line that is a message the person wrote or the agent answered (not a tool's output, not
/// what an agent's wrapper put in); None for other lines.
pub fn message_text(agent: &str, v: &Value) -> Option<String> {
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

/// The offset in `text` of the character that offset `low` of `text.to_lowercase()` is in (a few characters are
/// longer or shorter in lower case, such as "İ").
fn unlowered(text: &str, low: usize) -> usize {
    let mut n = 0;
    text.char_indices()
        .find(|(_, c)| {
            n += c.to_lowercase().map(char::len_utf8).sum::<usize>();
            n > low
        })
        .map_or(text.len(), |(i, _)| i)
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

/// A line `around` gave as plain words (`entities`, `plain_line`), its "…" kept.
pub fn snippet(line: &str) -> String {
    let (head, body) = match line.strip_prefix('…') { Some(b) => ("…", b), None => ("", line) };
    let (body, tail) = match body.strip_suffix('…') { Some(b) => (b, "…"), None => (body, "") };
    format!("{head}{}{tail}", plain_line(&without_tags(&entities(body))))
}

/// A line's text without the tags another program wrapped it in (a relayed message: `<message … ts="1">words`):
/// whole tags, and the end of one the cut started inside (`ts="1">words`) or the start of one it ended inside.
/// A `<` or `>` that is not a tag (`a > b`, `x < 3`) stays.
pub fn without_tags(line: &str) -> String {
    let mut t = line;
    if let Some(gt) = t.find('>') {
        let before = &t[..gt];
        if !before.contains('<') && before.contains("=\"") {
            t = &t[gt + 1..];
        }
    }
    let mut out = String::with_capacity(t.len());
    let mut rest = t;
    while let Some(lt) = rest.find('<') {
        let after = &rest[lt + 1..];
        let tag = after.chars().next().is_some_and(|c| c.is_ascii_alphabetic() || c == '/' || c == '!');
        if !tag {
            out.push_str(&rest[..=lt]);
            rest = after;
            continue;
        }
        out.push_str(&rest[..lt]);
        match after.find('>') {
            Some(gt) => rest = &after[gt + 1..],
            None => { rest = ""; break; }
        }
    }
    out.push_str(rest);
    out.trim().to_string()
}

/// The typed words, made ready once for every log.
struct Query<'a> {
    words: &'a [String],
    /// `raw_pattern` of each word.
    raw: Vec<Option<regex::bytes::Regex>>,
}

impl<'a> Query<'a> {
    fn new(words: &'a [String]) -> Query<'a> {
        Query { words, raw: words.iter().map(|w| raw_pattern(&[w])).collect() }
    }
}

/// Whether every word is in the session's title, folder, id or agent name, or in its messages. Some(None): the
/// words are all in the first four; Some(Some(line)): the messages were needed, and `line` is where the first of
/// those words is. None: some word is in neither.
pub fn search(s: &Session, words: &[String]) -> Option<Option<String>> {
    search_in(s, &Query::new(words), QUERY_BYTES, None)
}

/// The words still looked for in a log, and where the first one found is.
struct Left<'a> {
    agent: &'static str,
    words: Vec<&'a String>,
    first: Option<String>,
}

impl Left<'_> {
    /// Looks at one log line. True: every word was found.
    fn look(&mut self, line: &[u8]) -> bool {
        // A line that is not UTF-8 is skipped and the rest are still searched.
        let Ok(v) = serde_json::from_slice::<Value>(line) else { return false };
        let Some(text) = message_text(self.agent, &v) else { return false };
        let low = text.to_lowercase();
        let first = &mut self.first;
        self.words.retain(|w| match low.find(w.as_str()) {
            Some(i) => {
                if first.is_none() {
                    *first = Some(snippet(&around(&text, unlowered(&text, i))));
                }
                false
            }
            None => true,
        });
        self.words.is_empty()
    }
}

/// `search`, reading at most the last `max` bytes of the log. `known`: what the index says about the log; only the
/// message lines it names are read then, and what was written after them.
fn search_in(s: &Session, q: &Query, max: u64, known: Option<&Known>) -> Option<Option<String>> {
    let name = if s.agent == "claude" { "claude code" } else { s.agent };
    let hay = format!("{} {} {} {name}", s.title.as_deref().unwrap_or(""), s.cwd.as_deref().unwrap_or(""), s.id).to_lowercase();
    let missing: Vec<usize> = (0..q.words.len()).filter(|&i| !hay.contains(q.words[i].as_str())).collect();
    if missing.is_empty() {
        return Some(None);
    }
    let raw: Vec<&regex::bytes::Regex> = missing.iter().map(|&i| q.raw[i].as_ref()).collect::<Option<_>>()?;
    let mut left = Left { agent: s.agent, words: missing.iter().map(|&i| &q.words[i]).collect(), first: None };
    if let Some(found) = known.and_then(|k| search_known(s, k, &raw, &mut left, max)) {
        return found.then_some(left.first);
    }
    let data = tail_bytes(&s.path, max).ok()?.0;
    // A word that is nowhere in the log: no line is read as JSON.
    if raw.iter().any(|r| !r.is_match(&data)) {
        return None;
    }
    let found = lines_any(&data, &raw).any(|line| left.look(line));
    found.then_some(left.first)
}

/// The lines of `data` that one of `raw` finds something in.
fn lines_any<'a>(data: &'a [u8], raw: &'a [&regex::bytes::Regex]) -> Box<dyn Iterator<Item = &'a [u8]> + 'a> {
    if let [one] = raw {
        return Box::new(lines_with(data, one).map(|(_, l)| l));
    }
    let mut next: Vec<_> = raw.iter().map(|r| lines_with(data, r).peekable()).collect();
    Box::new(std::iter::from_fn(move || {
        let at = next.iter_mut().filter_map(|n| n.peek().map(|l| l.0)).min()?;
        let mut line = None;
        for n in &mut next {
            line = n.next_if(|l| l.0 == at).or(line);
        }
        line.map(|(_, l)| l)
    }))
}

/// `search_in` with the index: whether every word was found. None: the log or the index could not be read this way
/// (`left` is as it was).
fn search_known(s: &Session, k: &Known, raw: &[&regex::bytes::Regex], left: &mut Left, max: u64) -> Option<bool> {
    let (done, size) = k.rest();
    if size - done > max {
        return None;
    }
    // Opened only when something is read: most logs are left out without it.
    let mut file = None;
    let mut read = |from: u64, n: usize| {
        if n == 0 {
            return Some(vec![]);
        }
        let f = match &mut file {
            Some(f) => f,
            None => file.insert(std::fs::File::open(&s.path).ok()?),
        };
        let mut b = vec![0; n];
        f.seek(SeekFrom::Start(from)).and_then(|_| f.read_exact(&mut b)).ok().map(|()| b)
    };
    let rest = read(done, (size - done) as usize)?;
    // A word that no message has.
    if left.words.iter().zip(raw).any(|(w, r)| !k.may_have(w) && !r.is_match(&rest)) {
        return Some(false);
    }
    // As `tail_bytes` cuts: a line that starts right at the cut is left out with it.
    let cut = size.saturating_sub(max);
    let lines: Vec<(u64, usize)> = k.lines().ok()?.into_iter().filter(|l| cut == 0 || l.0 > cut).collect();
    let (mut i, mut step) = (0, 16 * 1024);
    while i < lines.len() {
        // The lines that end within `step` bytes, in one read.
        let from = lines[i].0;
        let n = lines[i..].iter().take_while(|l| l.0 + l.1 as u64 <= from + step).count().max(1);
        let last = lines[i + n - 1];
        // The log got shorter while it was read: nothing more is found in it.
        let Some(data) = read(from, (last.0 - from) as usize + last.1) else { return Some(false) };
        for l in &lines[i..i + n] {
            let at = (l.0 - from) as usize;
            let line = &data[at..at + l.1];
            if raw.iter().any(|r| r.is_match(line)) && left.look(line) {
                return Some(true);
            }
        }
        i += n;
        step = (step * 2).min(1 << 20);
    }
    let found = lines_any(&rest, raw).any(|l| left.look(l));
    Some(found)
}

/// How many logs are read side by side (fewer on a computer with fewer cores): each may be `QUERY_BYTES` in memory.
const SIDE: usize = 4;

/// `work(0)`, `work(1)`, … up to `n`, done a few at a time, each result given to `take` in that order, until it
/// says false.
pub fn in_order<T: Send>(n: usize, side: usize, work: impl Fn(usize) -> T + Sync, mut take: impl FnMut(T) -> bool) {
    use std::sync::atomic::{AtomicUsize, Ordering};
    let side = std::thread::available_parallelism().map_or(1, |c| c.get()).min(side).min(n);
    if side <= 1 {
        (0..n).all(|i| take(work(i)));
        return;
    }
    let next = AtomicUsize::new(0);
    let (tx, rx) = std::sync::mpsc::channel::<(usize, T)>();
    std::thread::scope(|s| {
        for _ in 0..side {
            let (tx, next, work) = (tx.clone(), &next, &work);
            s.spawn(move || loop {
                let i = next.fetch_add(1, Ordering::Relaxed);
                if i >= n || tx.send((i, work(i))).is_err() {
                    break;
                }
            });
        }
        drop(tx);
        let mut early: HashMap<usize, T> = HashMap::new();
        let mut at = 0;
        for (i, t) in rx {
            early.insert(i, t);
            while let Some(t) = early.remove(&at) {
                at += 1;
                if !take(t) {
                    // The workers stop after the log each is at.
                    next.store(n, Ordering::Relaxed);
                    return;
                }
            }
        }
    });
}

/// The conversations under Claude Code's `projects` folder and Codex's `sessions` folder, newest first, at most
/// `limit`. `folder`: only those that ran in that folder. Only the newest logs are opened: three times `limit`
/// with a folder (most are other folders'), else `limit` and a few more for the ones left out.
pub fn list(claude_projects: &Path, codex_sessions: &Path, folder: Option<&str>, limit: usize) -> Vec<Session> {
    list_matching(claude_projects, codex_sessions, folder, None, limit, &[], None, None).sessions.into_iter().map(|(s, _)| s).collect()
}

/// Every log, newest first.
pub fn all_logs(claude_projects: &Path, codex_sessions: &Path) -> Vec<Log> {
    let mut files: Vec<Log> = dirs(claude_projects).iter().flat_map(|d| logs("claude", d, |_| true)).collect();
    files.extend(dirs(codex_sessions).iter().flat_map(|y| dirs(y)).flat_map(|m| dirs(&m)).flat_map(|d| logs("codex", &d, |n| n.starts_with("rollout-"))));
    files.sort_by(|a, b| b.at.cmp(&a.at).then_with(|| a.path.cmp(&b.path)));
    files
}

/// What `list_matching` found, and how far it read.
pub struct Listing {
    pub sessions: Vec<(Session, Option<String>)>,
    /// The index of the first log not looked at (`total` when all were).
    pub next: usize,
    /// How many logs there are.
    pub total: usize,
    /// The index is missing logs, or is far behind them.
    pub behind: bool,
}

/// `list` with typed words (`words_of`): every log is looked at, not only the newest, and each session comes with
/// the line of its messages that matched (None when the title, folder, id or agent name had all the words).
/// `agent`: only that agent's ("claude" or "codex"). `part`: only the logs from that index on, at most that many that
/// are read whole (a long search in steps, each answered at once); a log the index knows costs next to nothing and is
/// not counted. `index`: what was kept about the logs (`histindex`); the answer is the same without it.
#[allow(clippy::too_many_arguments, reason = "one caller with the command's options")]
pub fn list_matching(claude_projects: &Path, codex_sessions: &Path, folder: Option<&str>, agent: Option<&str>, limit: usize, words: &[String], part: Option<(usize, usize)>, index: Option<&Index>) -> Listing {
    let mut files = all_logs(claude_projects, codex_sessions);
    let behind = index.is_none_or(|x| x.behind(files.iter().map(|f| (f.path.as_path(), f.stamp))));
    files.retain(|f| agent.is_none_or(|a| a == f.agent));
    let total = files.len();
    let folder = folder.map(|f| f.trim_end_matches('/'));
    let budget = if !words.is_empty() { usize::MAX } else if folder.is_some() { limit * 3 + 50 } else { limit + 50 };
    let (from, count) = part.unwrap_or((0, budget));
    let from = from.min(total);
    let mut out = vec![];
    let mut next = from;
    let rest = &files[from..];
    let known: Vec<Option<Known>> = rest.iter().map(|f| index.and_then(|x| x.get(&f.path, f.stamp))).collect();
    let mut reads = 0;
    let n = if part.is_none() { count.min(rest.len()) } else {
        known.iter().take_while(|k| { reads += k.is_none() as usize; reads <= count }).count()
    };
    let query = Query::new(words);
    let one = |i: usize| {
        let (f, k) = (&rest[i], known[i].as_ref());
        let s = match k.filter(|k| k.same).and_then(|k| k.session(f.agent, &f.path, ms(f.at))) {
            Some(s) => s,
            None => session_of(f.agent, &f.path, f.at),
        }?;
        if folder.is_some_and(|f| s.cwd.as_deref().map(|c| c.trim_end_matches('/')) != Some(f)) {
            return None;
        }
        let hit = if words.is_empty() { None } else { search_in(&s, &query, QUERY_BYTES, k)? };
        Some((s, hit))
    };
    let mut take = |found: Option<_>| {
        next += 1;
        out.extend(found);
        out.len() < limit
    };
    // Threads only for what takes long: reading logs. What the index answers is quicker than starting them.
    let open: Vec<bool> = known[..n].iter().map(|k| k.as_ref().is_none_or(|k| !k.same || !words.is_empty() && words.iter().all(|w| k.may_have(w)))).collect();
    if open.iter().filter(|&&o| o).count() < 8 {
        (0..n).all(|i| take(one(i)));
    } else {
        in_order(n, SIDE, one, take);
    }
    Listing { sessions: out, next, total, behind }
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
/// `part` (`--from`, `--scan`): only that many logs from that index on; a `scanned` line says where the next part
/// starts. Without a query, a `listed` line says whether older conversations were left out (`more`).
/// `dir`: where the index is (`histindex`). True: it should be made again.
#[allow(clippy::too_many_arguments, reason = "the command's options")]
pub fn run(env: &HashMap<String, String>, dir: Option<&Path>, folder: Option<&str>, agent: Option<&str>, limit: usize, query: Option<&str>, part: Option<(usize, usize)>, out: &mut JsonLines) -> bool {
    let (claude, codex) = roots(env);
    let words = query.map(words_of).unwrap_or_default();
    let limit = limit.clamp(1, MAX_LIMIT);
    let found = list_matching(&claude, &codex, folder, agent, limit, &words, part, dir.and_then(Index::read).as_ref());
    let n = found.sessions.len();
    for (s, hit) in found.sessions {
        let (resume, fork) = commands(&s);
        let mut line = json!({"type": "session", "agent": s.agent, "id": s.id, "cwd": s.cwd, "title": s.title, "at": s.at,
            "path": s.path.to_str(), "resume": resume, "fork": fork, "auto": s.auto, "branch": s.branch});
        if !words.is_empty() {
            line["match"] = json!(hit);
        }
        out.emit_value(line);
    }
    if part.is_some() {
        out.emit_value(json!({"type": "scanned", "next": found.next, "total": found.total}));
    } else if words.is_empty() {
        out.emit_value(json!({"type": "listed", "more": n >= limit && found.next < found.total, "total": found.total}));
    }
    found.behind
}

/// `history --index`: makes the index in `dir`.
pub fn index(env: &HashMap<String, String>, dir: &Path) {
    let (claude, codex) = roots(env);
    let _ = crate::histindex::update(dir, &claude, &codex);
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

/// Characters shown before a found word when a long message is cut around it.
const CUT_BEFORE: usize = 200;

/// A message cut to `SHOW_CHARS`: from its start, or, when the first of `words` is further in, from a little before
/// it, so the word stays in what is shown.
fn cut(s: &str, words: &[String]) -> String {
    let n = s.chars().count();
    if n <= SHOW_CHARS {
        return s.to_string();
    }
    let low = s.to_lowercase();
    let hit = words.iter().filter(|w| !w.is_empty()).filter_map(|w| low.find(w.as_str())).min().map(|b| low[..b].chars().count());
    let start = match hit {
        Some(h) if h + CUT_BEFORE > SHOW_CHARS => h.saturating_sub(CUT_BEFORE).min(n - SHOW_CHARS),
        _ => 0,
    };
    let mut t = String::new();
    if start > 0 {
        t.push('…');
    }
    t.extend(s.chars().skip(start).take(SHOW_CHARS));
    if start + SHOW_CHARS < n {
        t.push('…');
    }
    t
}

/// The messages of some log lines, oldest first: what the person wrote and what the agent answered (its tool calls
/// are counted on the answer after them, not shown).
fn turns_of(items: &[herdr_core::model::ConversationItem], words: &[String]) -> Vec<Value> {
    let mut turns: Vec<Value> = vec![];
    let mut tools = 0usize;
    for it in items {
        let at = it.timestamp.map(|t| (t * 1000.0) as i64);
        match &it.kind {
            ItemKind::UserText(s) => turns.push(json!({"type": "turn", "role": "user", "text": cut(s, words), "at": at})),
            ItemKind::AssistantText(s) => turns.push(json!({"type": "turn", "role": "assistant", "text": cut(s, words), "at": at, "tools": std::mem::take(&mut tools)})),
            ItemKind::ToolChips(chips) => tools += chips.iter().map(|c| c.calls.len()).sum::<usize>(),
            _ => {}
        }
    }
    turns
}

/// Whether a turn has one of the words (case ignored).
fn has_word(turn: &Value, words: &[String]) -> bool {
    let t = turn["text"].as_str().unwrap_or("").to_lowercase();
    words.iter().any(|w| t.contains(w.as_str()))
}

/// The file offset of the first line, in the last `max` bytes of a log, whose message has one of the words.
fn hit_offset(path: &Path, agent: &str, words: &[String], max: u64, known: Option<&Known>) -> Option<u64> {
    let any = raw_pattern(&words.iter().collect::<Vec<_>>())?;
    let has = |line: &[u8]| {
        let text = serde_json::from_slice::<Value>(line).ok().and_then(|v| message_text(agent, &v)).unwrap_or_default().to_lowercase();
        words.iter().any(|w| text.contains(w.as_str()))
    };
    let mut from = None;
    if let Some(k) = known {
        // The messages the index knows, read alone; what it does not know is read below.
        let (done, size) = k.rest();
        let cut = size.saturating_sub(max);
        if words.iter().any(|w| k.may_have(w)) {
            let mut f = std::fs::File::open(path).ok()?;
            for (at, n) in k.lines().ok()?.into_iter().filter(|l| cut == 0 || l.0 > cut) {
                let mut line = vec![0; n];
                f.seek(SeekFrom::Start(at)).and_then(|_| f.read_exact(&mut line)).ok()?;
                if any.is_match(&line) && has(&line) {
                    return Some(at);
                }
            }
        }
        from = Some(done).filter(|d| *d > cut);
    }
    let (data, start) = tail_bytes(path, from.map_or(Ok(max), |d| std::fs::metadata(path).map(|m| m.len().saturating_sub(d) + 1)).ok()?).ok()?;
    let found = lines_with(&data, &any).find(|(_, line)| has(line));
    found.map(|(at, _)| start + at as u64)
}

/// How many messages before a hit `history-show --query` shows, so the hit is read in its place.
pub const BEFORE_HIT: usize = 4;
/// Logs up to this size are read whole for `info`'s counts; a longer one gets none (null).
pub const COUNT_BYTES: u64 = 32 << 20;

/// When a timestamp ("2027-01-15T08:00:00.123Z") was, in ms.
fn when(v: &Value) -> Option<i64> {
    let t = v.get("timestamp")?.as_str()?;
    chrono::DateTime::parse_from_rfc3339(t).ok().map(|d| d.timestamp_millis())
}

/// The files a Codex patch names ("*** Update File: src/a.rs").
fn patch_files(text: &str, files: &mut std::collections::HashSet<String>) {
    for l in text.lines() {
        for mark in ["*** Update File: ", "*** Add File: ", "*** Delete File: "] {
            if let Some(f) = l.trim().strip_prefix(mark) {
                files.insert(f.trim().to_string());
            }
        }
    }
}

/// What the History screen says about a conversation over its messages: when it started, its branch, the first
/// thing the person wrote, and (for a log up to `COUNT_BYTES`) how many messages, files changed and commands run.
pub fn info(agent: &str, path: &Path, known: Option<&Known>) -> Value {
    let lines = head(path);
    let started = lines.iter().find_map(when);
    let s = if agent == "claude" { claude_session(path, SystemTime::UNIX_EPOCH) } else { codex_session(path, SystemTime::UNIX_EPOCH) };
    let first = lines.iter().filter_map(|l| message_text(agent, l).filter(|_| {
        if agent == "claude" { l.get("type").and_then(Value::as_str) == Some("user") } else { l.get("payload").and_then(|p| p.get("role")).and_then(Value::as_str) == Some("user") }
    })).find_map(|t| title(&t));
    let size = std::fs::metadata(path).map(|m| m.len()).unwrap_or(u64::MAX);
    let mut line = json!({"type": "info", "started": started, "branch": s.as_ref().and_then(|s| s.branch.clone()), "first": first,
        "messages": null, "edited": null, "commands": null});
    // As counted for the index, when the log is still the one counted.
    let counted = known.filter(|k| k.same).and_then(|k| k.counts());
    if let Some([messages, edited, commands]) = counted.or_else(|| (size <= COUNT_BYTES).then(|| count(agent, path))) {
        line["messages"] = json!(messages);
        line["edited"] = json!(edited);
        line["commands"] = json!(commands);
    }
    line
}

fn count(agent: &str, path: &Path) -> [usize; 3] {
    let mut c = Counts::default();
    if let Ok(f) = std::fs::File::open(path) {
        for l in BufReader::with_capacity(1 << 20, f).lines().map_while(Result::ok).filter(|l| may_be_message(agent, l) || may_be_call(agent, l)) {
            if let Ok(v) = serde_json::from_str::<Value>(&l) {
                c.look(agent, &v, message_text(agent, &v).is_some());
            }
        }
    }
    c.all()
}

/// False: the line has no tool call that `Counts` counts, seen without reading it as JSON.
pub fn may_be_call(agent: &str, line: &str) -> bool {
    match agent {
        "claude" => line.contains("\"tool_use\""),
        _ => ["\"function_call\"", "\"custom_tool_call\"", "\"local_shell_call\""].iter().any(|k| line.contains(k)),
    }
}

/// How many messages a log has, the files its agent changed and the commands it ran.
#[derive(Default)]
pub struct Counts {
    messages: usize,
    files: std::collections::HashSet<String>,
    commands: usize,
}

impl Counts {
    /// Messages, files, commands.
    pub fn all(&self) -> [usize; 3] {
        [self.messages, self.files.len(), self.commands]
    }

    /// Counts one log line; `message`: whether `message_text` gives its text.
    pub fn look(&mut self, agent: &str, v: &Value, message: bool) {
        self.messages += usize::from(message);
        let (files, commands) = (&mut self.files, &mut self.commands);
        if agent == "claude" {
            let Some(parts) = v.get("message").and_then(|m| m.get("content")).and_then(Value::as_array) else { return };
            for p in parts.iter().filter(|p| p.get("type").and_then(Value::as_str) == Some("tool_use")) {
                match p.get("name").and_then(Value::as_str) {
                    Some("Edit" | "Write" | "MultiEdit" | "NotebookEdit") => {
                        if let Some(f) = p.get("input").and_then(|i| i.get("file_path").or_else(|| i.get("notebook_path"))).and_then(Value::as_str) {
                            files.insert(f.to_string());
                        }
                    }
                    Some("Bash") => *commands += 1,
                    _ => {}
                }
            }
        } else if let Some(p) = v.get("payload") {
            let kind = p.get("type").and_then(Value::as_str);
            let name = p.get("name").and_then(Value::as_str);
            match (kind, name) {
                (Some("function_call" | "custom_tool_call"), Some("apply_patch")) => {
                    patch_files(p.get("input").or_else(|| p.get("arguments")).and_then(Value::as_str).unwrap_or(""), files)
                }
                (Some("function_call"), Some("shell" | "exec_command" | "shell_command" | "container.exec")) | (Some("local_shell_call"), _) => {
                    let args = p.get("arguments").and_then(Value::as_str).unwrap_or("");
                    // A patch sent through the shell is a change, not a command.
                    if args.contains("apply_patch") { patch_files(&args.replace("\\n", "\n"), files) } else { *commands += 1 }
                }
                _ => {}
            }
        }
    }
}

/// A log's messages, oldest first: what the person wrote and what the agent answered (its tool calls are counted,
/// not shown); an `info` line first. Without `query`: the last `SHOW_ITEMS`. With it: `SHOW_ITEMS` from a few
/// before the first message that has one of its words (read where it is in the log when the end has none), each
/// such message marked `hit`, and `hits` on `shown`. `earlier`/`later`: messages were left out before/after.
/// Err: why the log is not read.
pub fn show(env: &HashMap<String, String>, dir: Option<&Path>, path: &Path, query: Option<&str>, out: &mut JsonLines) -> Result<(), &'static str> {
    let (claude, codex) = roots(env);
    let Some((agent, real)) = listed(path, &claude, &codex) else { return Err("Not a conversation log of Claude Code or Codex on this computer.") };
    let Ok((range, items)) = tail::read_last(&real, tail::items_of) else { return Err("The log could not be read.") };
    let index = dir.and_then(Index::read);
    let stamp = std::fs::metadata(&real).ok().and_then(|m| Stamp::of(&m));
    let known = index.as_ref().zip(stamp).and_then(|(i, s)| i.get(&real, s).or_else(|| i.get(path, s)));
    let words = query.map(words_of).unwrap_or_default();
    let mut turns = turns_of(&items, &words);
    let (mut before_read, mut after_left) = (range.start > 0, false);
    if !words.is_empty() && !turns.iter().any(|t| has_word(t, &words)) {
        if let Some(at) = hit_offset(&real, agent, &words, QUERY_BYTES, known.as_ref()) {
            if let (Ok(before), Ok((after, next))) = (tail::read_before(&real, at, 256 * 1024), tail::read_after(&real, at, tail::BYTES, None)) {
                let lines: Vec<String> = before.lines.into_iter().chain(after.lines).collect();
                turns = turns_of(&tail::items(&lines), &words);
                before_read = before.start > 0;
                after_left = next < after.size;
            }
        }
    }
    let n = turns.len();
    let hit = if words.is_empty() { None } else { turns.iter().position(|t| has_word(t, &words)) };
    let from = match hit { Some(h) => h.saturating_sub(BEFORE_HIT).min(n.saturating_sub(SHOW_ITEMS)), None => n.saturating_sub(SHOW_ITEMS) };
    let to = (from + SHOW_ITEMS).min(n);
    let mut shown: Vec<Value> = turns.into_iter().skip(from).take(to - from).collect();
    let mut hits = 0;
    if !words.is_empty() {
        for t in &mut shown {
            let h = has_word(t, &words);
            hits += h as usize;
            t["hit"] = json!(h);
        }
    }
    out.emit_value(json!({"type": "shown", "agent": agent, "earlier": from > 0 || before_read, "later": to < n || after_left, "hits": hits}));
    out.emit_value(info(agent, &real, known.as_ref()));
    for t in shown {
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
    fn tags_around_a_relayed_message_are_left_out() {
        assert_eq!(snippet("…ts=\"true\"&gt;這邊 padding 也蠻醜&lt;/message&gt;…"), "…這邊 padding 也蠻醜…");
        assert_eq!(without_tags("<message from=\"human\">fix the bar</message>"), "fix the bar");
        assert_eq!(without_tags("if a > b and x < 3"), "if a > b and x < 3");
        assert_eq!(without_tags("words then <message id=\"1"), "words then");
    }

    #[test]
    fn a_long_message_is_cut_around_the_found_word() {
        let long = format!("{}worktree{}", "a".repeat(5000), "b".repeat(5000));
        let words = vec!["worktree".to_string()];
        let t = cut(&long, &words);
        assert!(t.contains("worktree"), "the word stays");
        assert!(t.starts_with('…') && t.ends_with('…'));
        assert_eq!(t.chars().count(), SHOW_CHARS + 2);
        assert!(cut(&long, &[]).starts_with("aaa"), "no words: from the start");
        let near = format!("worktree{}", "b".repeat(5000));
        assert!(cut(&near, &words).starts_with("worktree"));
    }

    #[test]
    fn logs_read_side_by_side_come_in_their_order() {
        let mut got = vec![];
        in_order(50, SIDE, |i| { std::thread::sleep(std::time::Duration::from_micros(((50 - i) % 7) as u64 * 200)); i }, |i| { got.push(i); got.len() < 20 });
        assert_eq!(got, (0..20).collect::<Vec<_>>(), "the first 20, in order, and no more");
        in_order(0, SIDE, |i| i, |_| panic!("nothing to do"));
    }

    #[test]
    fn plain_words() {
        assert_eq!(entities("&lt;!-- reply 1 --&gt; &amp; &#39;x&#x27; &quot;y&quot; &unknown; a & b"), "<!-- reply 1 --> & 'x' \"y\" &unknown; a & b");
        assert_eq!(title("&lt;!-- reply 1 --&gt;\nPlease look at the build"), Some("Please look at the build".into()), "an escaped tag is a tag");
        assert_eq!(plain_line("- **分支**: 我把 `claude/pr-status` 放進 [the worktree](https://x.y/z)"), "分支: 我把 claude/pr-status 放進 the worktree");
        assert_eq!(plain_line("## Log 檔"), "Log 檔");
        assert_eq!(plain_line("#12 is merged"), "#12 is merged", "a pull request is not a heading");
        assert_eq!(plain_line("1. 對，但   如果"), "對，但 如果");
        assert_eq!(plain_line("> - [ ] __init__ stays"), "__init__ stays");
        assert_eq!(title("**Fix** the `login`"), Some("Fix the login".into()));
        assert_eq!(snippet("…- **分支**: x…"), "…分支: x…");
        assert_eq!(snippet("- **What I left alone:** c9watch"), "What I left alone: c9watch");
    }

    #[test]
    fn a_search_that_starts_inside_a_character_still_reads_the_rest() {
        let d = tempfile::tempdir().unwrap();
        let path = d.path().join("s.jsonl");
        let first = serde_json::json!({"type": "user", "message": {"content": "日本語のテキスト"}}).to_string();
        let second = serde_json::json!({"type": "assistant", "message": {"content": [{"type": "text", "text": "the ORM is slow"}]}}).to_string();
        std::fs::write(&path, format!("{first}\n{second}\n")).unwrap();
        let s = Session { agent: "claude", id: "x".into(), cwd: None, title: None, at: 0, path: path.clone(), auto: false, branch: None };
        // Start two bytes into the first line's last character: that line is skipped, the next one found.
        let max = (second.len() + 1 + "テキスト\"}}".len() - 1) as u64;
        assert_eq!(search_in(&s, &Query::new(&words_of("orm")), max, None), Some(Some("the ORM is slow".into())));
        assert_eq!(search_in(&s, &Query::new(&words_of("テキスト")), max, None), None, "the cut line is not read");
    }

    #[test]
    fn the_commands() {
        let s = |agent: &'static str, id: &str| Session { agent, id: id.into(), cwd: None, title: None, at: 0, path: PathBuf::new(), auto: false, branch: None };
        let (r, f) = commands(&s("claude", "abc-123"));
        assert_eq!(r.map(|v| v.join(" ")), Some("claude --resume abc-123".into()));
        assert_eq!(f.map(|v| v.join(" ")), Some("claude --resume abc-123 --fork-session".into()));
        let (r, f) = commands(&s("codex", "0199-aa"));
        assert_eq!((r.map(|v| v.join(" ")), f), (Some("codex resume 0199-aa".into()), None));
        assert_eq!(commands(&s("claude", "a; rm -rf ~")), (None, None), "an id that is not one plain word gets no command");
    }
}
