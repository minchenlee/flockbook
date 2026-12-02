//! Swift: `Tail.swift`. Reads the end of a session log and parses it.

use herdr_core::ConversationItem;
use herdr_core::ConversationParser;
use serde_json::Value;
use std::io::{BufRead, Read, Seek, SeekFrom};
use std::path::Path;

/// The app shows the last 2 MB first; the mod does the same.
pub const BYTES: u64 = 2 * 1024 * 1024;

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Range {
    pub lines: Vec<String>,
    /// Each line's file offset.
    pub offsets: Vec<u64>,
    /// File offset of the first whole line read.
    pub start: u64,
    /// File size when read. Bytes after the last newline (a line still being written) are left for the next read.
    pub size: u64,
}

fn read_span(path: &Path, from: u64, to: u64) -> std::io::Result<Vec<u8>> {
    let mut f = std::fs::File::open(path)?;
    f.seek(SeekFrom::Start(from))?;
    let mut data = Vec::with_capacity((to - from) as usize);
    f.take(to - from).read_to_end(&mut data)?;
    Ok(data)
}

fn size_of(path: &Path) -> std::io::Result<u64> {
    let mut f = std::fs::File::open(path)?;
    f.seek(SeekFrom::End(0))
}

/// The whole lines from `from` (a line start), or else from the last `bytes` of the file, where a cut first line is
/// dropped. A last line with no newline yet is left out.
pub fn read(path: &Path, from: Option<u64>, bytes: u64) -> std::io::Result<Range> {
    let size = size_of(path)?;
    let mut start = match from {
        Some(f) => f.min(size),
        None => size.saturating_sub(bytes),
    };
    let data = read_span(path, start, size)?;
    let mut body: &[u8] = &data;
    if from.is_none() && start > 0 {
        let Some(nl) = memchr::memchr(b'\n', body) else {
            return Ok(Range { lines: vec![], offsets: vec![], start: size, size });
        };
        start += nl as u64 + 1;
        body = &body[nl + 1..];
    }
    let mut parts: Vec<&[u8]> = split_lines(body);
    parts.pop(); // after the last "\n": empty, or a line still being written
    let (lines, offsets) = whole(parts, start);
    Ok(Range { lines, offsets, start, size })
}

/// The non-empty lines of `parts` (split at newlines, the first at `start`), and their file offsets.
fn whole(parts: Vec<&[u8]>, start: u64) -> (Vec<String>, Vec<u64>) {
    let (mut lines, mut offsets, mut at) = (Vec::with_capacity(parts.len()), Vec::with_capacity(parts.len()), start);
    for p in parts {
        if !p.is_empty() {
            lines.push(text(p).into_owned());
            offsets.push(at);
        }
        at += p.len() as u64 + 1;
    }
    (lines, offsets)
}

/// `body` split at each newline, as `body.split(|&b| b == b'\n')` gives it (an empty last part after a last newline).
fn split_lines(body: &[u8]) -> Vec<&[u8]> {
    let mut out = Vec::with_capacity(body.len() / 1024 + 1);
    let mut from = 0;
    for nl in memchr::memchr_iter(b'\n', body) {
        out.push(&body[from..nl]);
        from = nl + 1;
    }
    out.push(&body[from..]);
    out
}

/// A line's text, as `String::from_utf8_lossy` gives it; valid UTF-8 (nearly every line) is checked the fast way.
fn text(p: &[u8]) -> std::borrow::Cow<'_, str> {
    match std::str::from_utf8(p) {
        Ok(s) => std::borrow::Cow::Borrowed(s),
        Err(_) => String::from_utf8_lossy(p),
    }
}

/// The whole lines that end before `before` (a line start): up to `bytes` back, a cut first line dropped.
/// `start` 0 means the file's start was reached.
pub fn read_before(path: &Path, before: u64, bytes: u64) -> std::io::Result<Range> {
    read_before_max(path, before, bytes, MAX_LINE)
}

/// The whole lines from `from` (a line start) on, about `bytes` of them, ending at `until` (a line start) at the
/// latest, else at the file's end (a last line with no newline yet is left out). One line longer than `bytes` is
/// read whole up to `MAX_LINE`; a longer one is skipped. Returns the lines and where the next read starts.
pub fn read_after(path: &Path, from: u64, bytes: u64, until: Option<u64>) -> std::io::Result<(Range, u64)> {
    let size = size_of(path)?;
    let stop = until.unwrap_or(size).min(size);
    let from = from.min(stop);
    let end = from.saturating_add(bytes.max(1)).min(stop);
    let data = read_span(path, from, end)?;
    // At `until` the last line is whole (it ends there); at the file's end it may still be being written.
    let whole_to = if until.is_some_and(|u| u <= size) && end == stop { Some(data.len()) } else { memchr::memrchr(b'\n', &data).map(|nl| nl + 1) };
    let empty = |next: u64| Ok((Range { lines: vec![], offsets: vec![], start: from, size }, next));
    let Some(n) = whole_to.filter(|&n| n > 0) else {
        if end >= stop {
            return empty(from); // nothing whole yet
        }
        // One line longer than `bytes`: its end, then read whole or skipped.
        let mut at = end;
        while at < stop {
            let chunk = read_span(path, at, (at + 64 * 1024).min(stop))?;
            if chunk.is_empty() {
                return empty(from); // the log got shorter while it was read
            }
            if let Some(nl) = memchr::memchr(b'\n', &chunk) {
                let next = at + nl as u64 + 1;
                if next - from > MAX_LINE {
                    return empty(next);
                }
                let data = read_span(path, from, next)?;
                let (lines, offsets) = whole(split_lines(&data[..data.len() - 1]), from);
                return Ok((Range { lines, offsets, start: from, size }, next));
            }
            at += chunk.len() as u64;
        }
        // To `until` with no newline: `until` ends it.
        if until.is_some_and(|u| u <= size) {
            let data = read_span(path, from, stop)?;
            let (lines, offsets) = whole(vec![&data[..]], from);
            return Ok((Range { lines, offsets, start: from, size }, stop));
        }
        return empty(from);
    };
    let body = &data[..n];
    let mut parts: Vec<&[u8]> = split_lines(body);
    if body.last() == Some(&b'\n') {
        parts.pop();
    }
    let (lines, offsets) = whole(parts, from);
    Ok((Range { lines, offsets, start: from, size }, from + n as u64))
}

/// A line longer than this before the range (a screenshot) is skipped, not read: rows do not show it whole.
pub const MAX_LINE: u64 = 16 * 1024 * 1024;

/// `read_before` with the longest line it reads whole: a longer one gives no lines and `start` at its start.
pub fn read_before_max(path: &Path, before: u64, bytes: u64, max_line: u64) -> std::io::Result<Range> {
    let size = size_of(path)?;
    let end = before.min(size);
    let mut start = end.saturating_sub(bytes);
    let data = read_span(path, start, end)?;
    let mut body: &[u8] = &data;
    if start > 0 {
        // The last byte is the newline that ends the line before `before`: a newline that starts a whole line
        // must come before it.
        let Some(nl) = memchr::memchr(b'\n', &body[..body.len().saturating_sub(1)]) else {
            // One line longer than `bytes` (a tool result with a screenshot): the range still moves back, to its
            // start (staying at `before` would stop older rows there for good). Read whole up to `max_line`.
            let from = line_start(path, start)?;
            if end - from > max_line {
                return Ok(Range { lines: vec![], offsets: vec![], start: from, size });
            }
            let data = read_span(path, from, end)?;
            let (lines, offsets) = whole(split_lines(&data), from);
            return Ok(Range { lines, offsets, start: from, size });
        };
        start += nl as u64 + 1;
        body = &body[nl + 1..];
    }
    let (lines, offsets) = whole(split_lines(body), start);
    Ok(Range { lines, offsets, start, size })
}

/// How far back the first read may go when the last `BYTES` hold no message (large lines that are not chat: an
/// `api-request-blob`, a user line with pictures cut at the range start). Equal to `feed::MAX_SPAN`, so a feed that
/// reads that far back still keeps its range start while the log grows.
pub const SEARCH_MAX: u64 = 8 * 1024 * 1024;

/// True when `items` hold a message (the owner's or the agent's text): what the chat, a glance and a summary need.
pub fn has_message(items: &[ConversationItem]) -> bool {
    items.iter().any(|it| matches!(it.kind, herdr_core::ItemKind::UserText(_) | herdr_core::ItemKind::AssistantText(_)))
}

/// The end of the log, as the app shows it first: the last `BYTES` (`read`). When they parse to nothing at all (only
/// large lines that are not chat), the `BYTES` before them too, and so on until a message is in (or the file's start,
/// or `SEARCH_MAX` back). A tail with any item (a long turn of tool calls) is read as before. `parse`: how
/// the caller reads items from a range; the items of the range returned come back with it, parsed whole.
pub fn read_last(path: &Path, parse: impl Fn(&Range) -> Vec<ConversationItem>) -> std::io::Result<(Range, Vec<ConversationItem>)> {
    read_last_in(path, BYTES, SEARCH_MAX, parse)
}

/// `read_last` with the step and the limit: `start` stays at least `size - max` (unless the file's start is nearer).
pub fn read_last_in(path: &Path, bytes: u64, max: u64, parse: impl Fn(&Range) -> Vec<ConversationItem>) -> std::io::Result<(Range, Vec<ConversationItem>)> {
    let mut r = read(path, None, bytes)?;
    let items = parse(&r);
    if !items.is_empty() || r.start == 0 {
        return Ok((r, items));
    }
    // With no whole line read, `start` may be inside a line still being written (no newline yet): step from its start.
    if r.lines.is_empty() {
        r.start = line_start(path, r.start)?;
    }
    let mut found = false;
    while !found && r.start > 0 && r.size - r.start < max {
        let left = max - (r.size - r.start);
        let chunk = read_before_max(path, r.start, bytes.min(left), left)?;
        if chunk.start >= r.start || (chunk.lines.is_empty() && r.size - chunk.start > max) {
            break; // no step back, or a line longer than the limit: keep what was read
        }
        found = has_message(&parse(&chunk));
        r.lines.splice(0..0, chunk.lines);
        r.offsets.splice(0..0, chunk.offsets);
        r.start = chunk.start;
    }
    // Parsed whole: a tool result in a later chunk still finds its call.
    let items = parse(&r);
    Ok((r, items))
}

/// The start of the line that holds byte `at`: just after the newline before it, or 0.
fn line_start(path: &Path, at: u64) -> std::io::Result<u64> {
    const STEP: u64 = 64 * 1024;
    let mut end = at;
    while end > 0 {
        let from = end.saturating_sub(STEP);
        let data = read_span(path, from, end)?;
        if let Some(nl) = memchr::memrchr(b'\n', &data) {
            return Ok(from + nl as u64 + 1);
        }
        end = from;
    }
    Ok(0)
}

/// `items` of a range's lines (for `read_last`).
pub fn items_of(range: &Range) -> Vec<ConversationItem> {
    items(&range.lines)
}

pub fn items(lines: &[String]) -> Vec<ConversationItem> {
    let mut p = ConversationParser::new();
    for l in lines {
        p.feed(l);
    }
    p.items()
}

/// `items`, with each line's file offset (`start`: the first line's): picture refs point into the log. Codex, Grok and
/// Cursor items then get ids from their offsets, so rows differ from `items`' (only `serve` reads this way).
pub fn items_at(range: &Range) -> Vec<ConversationItem> {
    let mut p = ConversationParser::new();
    for (l, at) in range.lines.iter().zip(&range.offsets) {
        p.feed_at(l, Some(*at));
    }
    p.items()
}

/// `items_at` without the picture offsets: rows then carry no pictures, as from `items`, but Codex, Grok and Cursor
/// ids still come from line offsets. An id then names the same message whatever range was read (from the file's
/// start in Resources, the last 2 MB in the feed, a page before it with --before).
pub fn items_ids(range: &Range) -> Vec<ConversationItem> {
    without_pictures(items_at(range))
}

/// The items with no picture offsets (see `items_ids`).
pub fn without_pictures(mut items: Vec<ConversationItem>) -> Vec<ConversationItem> {
    for it in &mut items {
        for r in &mut it.images {
            r.offset = None;
            r.file = None;
        }
        if let herdr_core::ItemKind::ToolChips(chips) = &mut it.kind {
            for r in chips.iter_mut().flat_map(|c| &mut c.calls).flat_map(|x| &mut x.images) {
                r.offset = None;
                r.file = None;
            }
        }
    }
    items
}

/// The whole lines in `from..to` (`from` a line start), read in pieces, not all at once: `f(line, offset)` for each
/// line that is not empty, as `read` gives them. Returns where the last whole line ends; bytes after it (a line still
/// being written) are left for the next read.
pub fn each_line(path: &Path, from: u64, to: u64, mut f: impl FnMut(&str, u64)) -> std::io::Result<u64> {
    let mut file = std::fs::File::open(path)?;
    file.seek(SeekFrom::Start(from))?;
    let mut r = std::io::BufReader::with_capacity(1 << 20, file.take(to.saturating_sub(from)));
    let (mut at, mut buf) = (from, Vec::new());
    loop {
        buf.clear();
        let n = r.read_until(b'\n', &mut buf)?;
        if n == 0 || buf.last() != Some(&b'\n') {
            return Ok(at);
        }
        if n > 1 {
            f(&text(&buf[..n - 1]), at);
        }
        at += n as u64;
    }
}

/// The model named by the newest assistant line, for logs with no status line.
pub fn model(lines: &[String]) -> Option<String> {
    for l in lines.iter().rev().filter(|l| l.contains("\"model\"")) {
        let Ok(o) = serde_json::from_str::<Value>(l) else { continue };
        if !o.is_object() {
            continue;
        }
        if let Some(m) = o.get("message").and_then(|m| m.get("model")).and_then(Value::as_str) {
            if !m.is_empty() && !m.starts_with('<') {
                return Some(m.into());
            }
        }
        if let Some(m) = o.get("payload").and_then(|m| m.get("model")).and_then(Value::as_str) {
            if !m.is_empty() {
                return Some(m.into());
            }
        }
    }
    None
}
