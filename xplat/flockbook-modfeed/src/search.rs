//! `search`: the chat's messages that hold a text, newest first, read in parts.
//!
//! Only what the chat draws as text is searched: the owner's messages, the agent's replies and notes from other
//! agents, as `rows::row` makes them (cut at `TEXT_CAP`, a note without its `<hc>` tag). Tool calls, their results
//! and thinking are not. A match is case-insensitive (Unicode lower case); offsets are UTF-16 code units into the
//! row's `text`, as `links` are, so the mod can mark them in what it draws.
//!
//! Each call reads the lines that end before `before` (the log's end at first), about `bytes` of them, and prints
//! their hits newest first; `end` says where the next call goes on (`before`) and whether any of the log is left.
//! Logs that are not read in parts (`resources::in_parts`: Grok, pi, agy, Cursor) are read whole in one call.

use crate::protocol::JsonLines;
use crate::{rows, tail};
use herdr_core::ItemKind;
use serde::Serialize;
use std::collections::HashMap;
use std::path::Path;

/// What one call reads by default: about 0.2 s of parsing on a fast Mac.
pub const BYTES: u64 = 64 * 1024 * 1024;
/// Hits after which a search stops (the mod shows "500+").
pub const LIMIT: usize = 500;

#[derive(Serialize, Clone, Debug, PartialEq)]
pub struct Hit {
    /// Always "hit".
    #[serde(rename = "type")]
    pub kind_tag: &'static str,
    /// The row's id, as `feed` gives it.
    pub row: String,
    /// "user" or "assistant".
    pub k: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub ts: Option<i64>,
    /// The file offset of the line the message is on.
    pub line: u64,
    /// The start of the line after it: `feed --before <upto>` reads the message (as its last rows).
    pub upto: u64,
    /// Where the text is, as [start, end) in UTF-16 code units of the row's `text`, in order.
    pub at: Vec<[usize; 2]>,
}

/// What a call read: where the next call goes on, and how many hits it printed.
#[derive(Debug, PartialEq, Eq)]
pub struct Done {
    /// The start of the lines read; 0: the log's start was reached.
    pub before: u64,
    /// The log's size now.
    pub size: u64,
    pub hits: usize,
    /// `limit` was reached: older hits were not looked for.
    pub capped: bool,
}

/// The text folded for a match, with each folded byte's char in `text`: its UTF-16 start and end.
fn folded(text: &str) -> (String, Vec<(usize, usize)>) {
    let (mut out, mut map, mut u) = (String::with_capacity(text.len()), Vec::with_capacity(text.len()), 0usize);
    for c in text.chars() {
        let e = u + c.len_utf16();
        for l in c.to_lowercase() {
            let n = l.len_utf8();
            out.push(l);
            map.extend(std::iter::repeat_n((u, e), n));
        }
        u = e;
    }
    (out, map)
}

/// Where `q` is in `text`, case-insensitive, as UTF-16 [start, end) in `text`; matches do not overlap.
pub fn find(text: &str, q: &str) -> Vec<[usize; 2]> {
    let q: String = q.chars().flat_map(char::to_lowercase).collect();
    if q.is_empty() {
        return vec![];
    }
    let (t, map) = folded(text);
    let mut out: Vec<[usize; 2]> = vec![];
    let mut from = 0;
    while let Some(i) = t[from..].find(&q) {
        let (s, e) = (from + i, from + i + q.len());
        let a = [map[s].0, map[e - 1].1];
        // One char that folds to several (İ) can hold the end of one match and the start of the next.
        if out.last().is_none_or(|l| a[0] >= l[1]) {
            out.push(a);
        }
        from = e;
    }
    out
}

/// An item's id and how long its text is: a change means the line just fed changed it.
fn sig(it: Option<&herdr_core::ConversationItem>) -> Option<(String, usize)> {
    it.map(|it| {
        let n = match &it.kind {
            ItemKind::UserText(t) | ItemKind::AssistantText(t) => t.len(),
            _ => 0,
        };
        (it.id.clone(), n)
    })
}

/// The text items of `range`, with the line each is on and the start of the line after the last line that changed
/// it. `end`: where the range's last line ends. Kept by item id, so a reply streamed over several lines (Grok) ends
/// at its last piece, and a pi branch switch, which rebuilds the items, keeps where each item was first read. A pi
/// item's `line` is its own line (`pi_offset`), also when a later switch is what shows it.
fn texts(range: &tail::Range, end: u64) -> Vec<(herdr_core::ConversationItem, (u64, u64))> {
    let mut p = herdr_core::ConversationParser::new();
    let mut pos: HashMap<String, (u64, u64)> = HashMap::new();
    let (mut n, mut last) = (0usize, None);
    for (i, (l, at)) in range.lines.iter().zip(&range.offsets).enumerate() {
        p.feed_at(l, Some(*at));
        let here = (*at, range.offsets.get(i + 1).copied().unwrap_or(end));
        let m = p.done_len();
        let rebuilt = m < n || (n > 0 && p.done_at(n - 1).map(|it| &it.id) != last.as_ref().map(|s: &(String, usize)| &s.0));
        for j in (if rebuilt { 0 } else { n })..m {
            if let Some(it) = p.done_at(j) {
                pos.entry(it.id.clone()).or_insert(here);
            }
        }
        let now = sig(p.done_at(m.saturating_sub(1)));
        if !rebuilt && m == n && m > 0 && now != last {
            if let Some((id, _)) = &now {
                pos.entry(id.clone()).and_modify(|p| p.1 = here.1).or_insert(here);
            }
        }
        (n, last) = (m, now);
    }
    // The text items of `p.items()`: all finished (its chips and pending call are not text), so taken from there.
    let texts: Vec<herdr_core::ConversationItem> = (0..p.done_len())
        .filter_map(|j| p.done_at(j))
        .filter(|it| matches!(it.kind, ItemKind::UserText(_) | ItemKind::AssistantText(_)))
        .cloned()
        .collect();
    tail::without_pictures(texts)
        .into_iter()
        .map(|it| {
            let (mut line, upto) = pos.get(&it.id).copied().unwrap_or((range.start, end));
            // pi: `line` is the message's own line; `upto` stays where it is shown (after a later branch switch), so
            // `feed --before <upto>` reads the switch too.
            if let Some(o) = p.pi_offset(&it.id).filter(|o| *o >= range.start && *o < upto) {
                line = o;
            }
            (it, (line, upto))
        })
        .collect()
}

/// Prints the hits of `q` in the lines before `before` (None: the log's end), newest first, at most `limit`.
/// `whole`: the log is not read in parts (`resources::in_parts`), so all of it is read now.
pub fn run(path: &Path, q: &str, before: Option<u64>, bytes: u64, limit: usize, whole: bool, out: &mut JsonLines) -> std::io::Result<Done> {
    let size = std::fs::metadata(path)?.len();
    let end = before.unwrap_or(size).min(size);
    let range = if whole { tail::read(path, Some(0), size)? } else { tail::read_before(path, end, bytes.max(1))? };
    let mut done = Done { before: if whole { 0 } else { range.start }, size, hits: 0, capped: false };
    if !whole && range.start >= end {
        // No step back (a line longer than `tail::MAX_LINE` at the log's start): nothing older to read.
        done.before = 0;
        return Ok(done);
    }
    // A whole read leaves out a last line with no newline yet; a read before `end` ends there.
    let last = if whole { range.offsets.last().zip(range.lines.last()).map_or(0, |(o, l)| o + l.len() as u64 + 1) } else { end };
    for (it, (line, upto)) in texts(&range, last).into_iter().rev() {
        // As `rows::row` gives its text (only that is searched), without the links and pictures it adds.
        let Some((k, text)) = rows::text_of(&it) else { continue };
        let at = find(&text, q);
        if at.is_empty() {
            continue;
        }
        done.hits += at.len();
        out.emit(&Hit { kind_tag: "hit", row: it.id, k: k.into(), ts: rows::ms(it.timestamp), line, upto, at });
        if done.hits >= limit {
            done.capped = true;
            break;
        }
    }
    Ok(done)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn case_cjk_korean_and_utf16() {
        assert_eq!(find("Hello hello HELLO", "hello"), [[0, 5], [6, 11], [12, 17]]);
        assert_eq!(find("修好了，好的", "好"), [[1, 2], [4, 5]]);
        assert_eq!(find("확인했습니다. 합니다", "합니다"), [[8, 11]]);
        // A char outside the BMP is two UTF-16 units.
        assert_eq!(find("😀 Fix", "fix"), [[3, 6]]);
        assert_eq!(find("ÄBC äbc", "äb"), [[0, 2], [4, 6]]);
        assert_eq!(find("aaaa", "aa"), [[0, 2], [2, 4]]);
        assert!(find("abc", "").is_empty());
        assert!(find("abc", "x").is_empty());
        // İ folds to two chars ("i̇"): the match covers the whole original char.
        assert_eq!(find("İstanbul", "i"), [[0, 1]]);
        assert_eq!(find("Straße STRASSE", "straße"), [[0, 6]]);
    }
}
