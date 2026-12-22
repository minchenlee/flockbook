//! Swift: `Feed.swift`. `feed`: the rows of one agent's conversation, whole the first time and as a splice after.
//!
//! The sidecar keeps no process between calls. The mod passes back the `cursor` of the last answer; the sidecar keeps
//! the rows it printed for that cursor (their hashes) in the cache file. When the log grew, it parses the same range
//! again, compares, and prints only the rows from the first one that changed: `splice {at}` and the rows after it.

use crate::protocol::{fnv1a, JsonLines};
use crate::{rows, tail};
use herdr_core::util::Date;
use serde::{Deserialize, Serialize};
use serde_json::json;
use std::path::Path;

/// The range parsed again on each growth stops growing here; then the sidecar starts a new 2 MB tail (splice 0).
pub const MAX_SPAN: u64 = 8 * 1024 * 1024;

#[derive(Serialize, Deserialize, Clone, Debug, PartialEq, Eq)]
pub struct State {
    pub path: String,
    pub start: u64,
    pub size: u64,
    pub hashes: Vec<String>,
}

impl State {
    pub fn cursor(&self) -> String {
        format!("{CURSOR_V}.{}.{}.{}.{}", fnv1a(&self.path), self.start, self.size, fnv1a(&self.hashes.join(",")))
    }
}

#[derive(Debug, PartialEq, Eq)]
struct Cursor {
    path_hash: String,
    start: u64,
    size: u64,
    rows_hash: String,
}

/// The cursor's first field. 2: Codex, Grok and Cursor row ids from line offsets (`cx@N`). 3: links carry `block`
/// (mdsplit.rs). An older cursor names rows sent before, so it gets everything again (the mod then drops the older
/// rows it read with it).
pub const CURSOR_V: &str = "3";

fn parse(c: Option<&str>) -> Option<Cursor> {
    let p: Vec<&str> = c?.split('.').collect();
    if p.len() != 5 || p[0] != CURSOR_V {
        return None;
    }
    Some(Cursor { path_hash: p[1].into(), start: p[2].parse().ok()?, size: p[3].parse().ok()?, rows_hash: p[4].into() })
}

/// Prints the `log` line and the rows (or `unchanged`) for `path`, and returns the state to keep.
/// `previous`: the state kept for this terminal. It counts only when `cursor` names it. `pictures`: rows say where
/// their pictures are in the log (`items_at`).
#[allow(clippy::too_many_arguments)]
pub fn run<Tz: chrono::TimeZone>(
    path: Option<&Path>,
    agent: &str,
    cursor: Option<&str>,
    previous: Option<&State>,
    pictures: bool,
    out: &mut JsonLines,
    now: &Date,
    tz: &Tz,
) -> std::io::Result<Option<State>> {
    let Some(url) = path else {
        out.emit_value(json!({"type": "log", "agent": agent, "path": null}));
        out.emit_value(json!({"type": "splice", "at": 0, "count": 0}));
        return Ok(None);
    };
    let path_s = url.to_string_lossy().to_string();
    let size = std::fs::metadata(url).map(|m| m.len()).unwrap_or(0);
    let c = parse(cursor);
    let prev = previous.filter(|p| {
        c.as_ref().is_some_and(|c| {
            c.path_hash == fnv1a(&p.path) && c.start == p.start && c.size == p.size && c.rows_hash == fnv1a(&p.hashes.join(","))
        })
    });
    if let Some(prev) = prev {
        if prev.path == path_s && prev.size == size {
            out.emit_value(json!({"type": "log", "agent": agent, "path": path_s, "start": prev.start, "size": size, "cursor": prev.cursor()}));
            out.emit_value(json!({"type": "unchanged"}));
            return Ok(Some(prev.clone()));
        }
    }
    // Keep the old range start while the log only grew and the range is not too big.
    let keep = prev.and_then(|p| (p.path == path_s && size >= p.size && size - p.start <= MAX_SPAN).then_some(p.start));
    // A new range: the end of the log, stepped back past large lines that are not chat (`tail::read_last`).
    let (range, items) = match keep {
        Some(k) => {
            let r = tail::read(url, Some(k), tail::BYTES)?;
            let items = parsed(&r, pictures);
            (r, items)
        }
        None => tail::read_last(url, |r| parsed(r, pictures))?,
    };
    let rs = rows::rows(&items, now, tz);
    let mut enc = JsonLines::new();
    for r in &rs {
        enc.emit(r);
    }
    let hashes: Vec<String> = enc.lines.iter().map(|l| fnv1a(l)).collect();
    let mut at = 0;
    if let (Some(prev), Some(_)) = (prev, keep) {
        while at < prev.hashes.len().min(hashes.len()) && prev.hashes[at] == hashes[at] {
            at += 1;
        }
    }
    let state = State { path: path_s.clone(), start: range.start, size: range.size, hashes };
    let mut log = json!({"type": "log", "agent": agent, "path": path_s, "start": range.start, "size": range.size, "cursor": state.cursor()});
    if let Some(m) = tail::model(&range.lines) {
        log["model"] = json!(m);
    }
    out.emit_value(log);
    out.emit_value(json!({"type": "splice", "at": at, "count": rs.len()}));
    for l in &enc.lines[at..] {
        out.raw(l.clone());
    }
    Ok(Some(state))
}

/// How far past a page's end `page` reads for what the log says about it, and how much at a time.
const AHEAD: u64 = tail::BYTES;
const AHEAD_STEP: u64 = 256 * 1024;

/// The rows of a page: the lines of `range`, which end at `end`. A page may end anywhere in a turn, so the lines
/// after it are read too (`AHEAD` at most), only for what they say about the page: the results of its calls and
/// questions (a call answered on the next line does not wait for the owner), and whether its last turn goes on (then
/// it has no footer yet). A call that the log still leaves waiting after them stays a request to the owner. Their own
/// rows are not given. A page that ends where the log does is as `rows` gives it.
fn page<Tz: chrono::TimeZone>(path: &Path, range: &tail::Range, end: u64, pictures: bool, now: &Date, tz: &Tz) -> std::io::Result<Vec<rows::FeedRow>> {
    let mut p = herdr_core::ConversationParser::new();
    for (l, at) in range.lines.iter().zip(&range.offsets) {
        p.feed_at(l, Some(*at));
    }
    let mut items = p.items();
    let (mut at, mut goes_on, mut waiting) = (end, false, std::collections::HashSet::new());
    // The log read on without a page end, only while a call or question of the page waits: it says if one still does.
    let mut whole = None;
    while at < range.size && at - end < AHEAD {
        let (after, next) = tail::read_after(path, at, AHEAD_STEP, None)?;
        if next <= at {
            break; // a line still being written
        }
        if at == end {
            waiting = p.waiting();
            whole = (!waiting.is_empty()).then(|| p.clone());
            p.end_page();
            items = p.items();
        }
        at = next;
        let n = items.len();
        for (l, at) in after.lines.iter().zip(&after.offsets) {
            p.feed_at(l, Some(*at));
            if let Some(w) = &mut whole {
                w.feed_at(l, Some(*at));
            }
        }
        let all = p.items();
        // A pi log can go on from an earlier entry: the page is then of a branch no longer shown, and stays as it was.
        if all.len() < n || all.iter().zip(&items).any(|(a, b)| a.id != b.id) {
            whole = None;
            break;
        }
        goes_on = all.get(n).is_some_and(|it| !matches!(it.kind, herdr_core::ItemKind::UserText(_)));
        let known = all.len() > n;
        items = all;
        items.truncate(n);
        if known && waiting.is_disjoint(&p.waiting()) {
            break;
        }
    }
    let asks = whole.and_then(|w| match w.items().pop()?.kind {
        herdr_core::ItemKind::PermissionRequest(r) => Some(r.tool_use_id),
        _ => None,
    });
    if asks.is_some_and(|id| waiting.contains(&id)) {
        p.reopen_page(items.len());
        items = p.items();
    }
    let items = if pictures { items } else { tail::without_pictures(items) };
    let mut rs = rows::rows(&items, now, tz);
    if goes_on && rs.last().is_some_and(|r| r.k == "footer") {
        rs.pop();
    }
    Ok(rs)
}

/// `feed --before <start>`: the rows of the 2 MB before `start`. A range with no rows (large lines that are not chat)
/// takes the 2 MB before it too, up to `tail::SEARCH_MAX` back. Keeps no state.
pub fn older<Tz: chrono::TimeZone>(path: &Path, before: u64, pictures: bool, out: &mut JsonLines, now: &Date, tz: &Tz) -> std::io::Result<()> {
    let mut range = tail::read_before(path, before, tail::BYTES)?;
    let end = before.min(range.size);
    let mut rs = page(path, &range, end, pictures, now, tz)?;
    while rs.is_empty() && range.start > 0 && before - range.start < tail::SEARCH_MAX {
        let more = tail::read_before(path, range.start, tail::BYTES)?;
        if more.start >= range.start {
            break;
        }
        range.lines.splice(0..0, more.lines);
        range.offsets.splice(0..0, more.offsets);
        range.start = more.start;
        // Parsed whole: a tool result in the later part still finds its call.
        rs = page(path, &range, end, pictures, now, tz)?;
    }
    out.emit_value(json!({"type": "older", "path": path.to_string_lossy(), "start": range.start, "count": rs.len()}));
    for r in &rs {
        out.emit(r);
    }
    Ok(())
}

/// `feed --after <start>`: the rows of the 2 MB from `start` (a line start) on, to `until` at most (the start of
/// the range the chat holds below, so the two meet). A range with no rows takes the 2 MB after it too, up to
/// `tail::SEARCH_MAX`. Keeps no state. `end`: where the next `--after` goes on; `more`: lines are left before
/// `until` (or the log's end).
#[allow(clippy::too_many_arguments)]
pub fn newer<Tz: chrono::TimeZone>(path: &Path, start: u64, until: Option<u64>, pictures: bool, out: &mut JsonLines, now: &Date, tz: &Tz) -> std::io::Result<()> {
    let (mut range, mut end) = tail::read_after(path, start, tail::BYTES, until)?;
    let mut rs = page(path, &range, end, pictures, now, tz)?;
    let stop = until.unwrap_or(range.size).min(range.size);
    while rs.is_empty() && end < stop && end - start < tail::SEARCH_MAX {
        let (more, next) = tail::read_after(path, end, tail::BYTES, until)?;
        if next <= end {
            break;
        }
        range.lines.extend(more.lines);
        range.offsets.extend(more.offsets);
        end = next;
        rs = page(path, &range, end, pictures, now, tz)?;
    }
    out.emit_value(json!({"type": "newer", "path": path.to_string_lossy(), "start": range.start, "end": end, "more": end < stop, "count": rs.len()}));
    for r in &rs {
        out.emit(r);
    }
    Ok(())
}

fn parsed(range: &tail::Range, pictures: bool) -> Vec<herdr_core::ConversationItem> {
    if pictures {
        tail::items_at(range)
    } else {
        tail::items_ids(range)
    }
}
