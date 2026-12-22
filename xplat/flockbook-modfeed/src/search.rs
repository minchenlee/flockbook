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
use serde::{Deserialize, Serialize};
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

type Placed<T> = Vec<(T, (u64, u64))>;

/// The text items of `range`, with the line each is on and the start of the line after the last line that changed
/// it. `end`: where the range's last line ends. Kept by item id, so a reply streamed over several lines (Grok) ends
/// at its last piece, and a pi branch switch, which rebuilds the items, keeps where each item was first read. A pi
/// item's `line` is its own line (`pi_offset`), also when a later switch is what shows it.
fn texts(range: &tail::Range, end: u64) -> Placed<herdr_core::ConversationItem> {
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

/// A message as a search looks at it: the row it is, and its text.
#[derive(Serialize, Deserialize, Clone, Debug, PartialEq)]
struct Text {
    row: String,
    k: String,
    ts: Option<i64>,
    text: String,
}

/// As `rows::row` gives its text (only that is searched), without the links and pictures it adds.
fn text(it: &herdr_core::ConversationItem) -> Option<Text> {
    let (k, text) = rows::text_of(it)?;
    Some(Text { row: it.id.clone(), k: k.into(), ts: rows::ms(it.timestamp), text: text.to_string() })
}

/// The messages of `texts`, oldest first, with their places.
fn found(texts: Placed<herdr_core::ConversationItem>) -> Placed<Text> {
    texts.into_iter().filter_map(|(it, at)| Some((text(&it)?, at))).collect()
}

fn lower(q: &str) -> String {
    q.chars().flat_map(char::to_lowercase).collect()
}

/// Prints the hits of `q` in one message. True: `limit` is reached.
fn hit(t: Text, (line, upto): (u64, u64), q: &str, limit: usize, done: &mut Done, out: &mut JsonLines) -> bool {
    let at = find(&t.text, q);
    if at.is_empty() {
        return false;
    }
    done.hits += at.len();
    out.emit(&Hit { kind_tag: "hit", row: t.row, k: t.k, ts: t.ts, line, upto, at });
    done.capped = done.hits >= limit;
    done.capped
}

/// Prints the hits of `q` in the lines before `before` (None: the log's end), newest first, at most `limit`.
/// `whole`: the log is not read in parts (`resources::in_parts`), so all of it is read now.
pub fn run(path: &Path, q: &str, before: Option<u64>, bytes: u64, limit: usize, whole: bool, out: &mut JsonLines) -> std::io::Result<Done> {
    run_in(path, q, before, bytes, limit, whole, None, out)
}

/// `run`, with a folder where what was read of a part is kept (`Kept`), so the next search in it reads little.
/// An empty `q` only makes that ready.
#[allow(clippy::too_many_arguments, reason = "the command's options")]
pub fn run_in(path: &Path, q: &str, before: Option<u64>, bytes: u64, limit: usize, whole: bool, dir: Option<&Path>, out: &mut JsonLines) -> std::io::Result<Done> {
    let size = std::fs::metadata(path)?.len();
    let end = before.unwrap_or(size).min(size);
    if whole && q.is_empty() {
        return Ok(Done { before: 0, size, hits: 0, capped: false });
    }
    let keep_at = dir.filter(|_| !whole).map(|d| d.join(format!("{}.json", crate::protocol::fnv1a(&format!("{}\n{before:?}\n{bytes}", path.display())))));
    if let Some(k) = keep_at.as_deref().and_then(|at| Kept::read(at, path, end, before.is_some())) {
        if let Some(d) = k.search(path, q, size, end, limit, out)? {
            return Ok(d);
        }
    }
    let range = if whole { tail::read(path, Some(0), size)? } else { tail::read_before(path, end, bytes.max(1))? };
    let mut done = Done { before: if whole { 0 } else { range.start }, size, hits: 0, capped: false };
    if !whole && range.start >= end {
        // No step back (a line longer than `tail::MAX_LINE` at the log's start): nothing older to read.
        done.before = 0;
        return Ok(done);
    }
    // A whole read leaves out a last line with no newline yet; a read before `end` ends there.
    let last = if whole { range.offsets.last().zip(range.lines.last()).map_or(0, |(o, l)| o + l.len() as u64 + 1) } else { end };
    let all = found(texts(&range, last));
    if let Some(at) = keep_at {
        if let Some(d) = Kept::make(path, &range, end, before.is_some(), &all) {
            crate::resources::keep_bytes(&d, &at);
        }
    }
    for (t, at) in all.into_iter().rev() {
        if hit(t, at, q, limit, &mut done, out) {
            break;
        }
    }
    Ok(done)
}

/// A change to what a message's text is, or to `Kept`: what an older helper kept is not used.
const KEPT_VERSION: u32 = 1;
/// How far from the end the first try for a place that no later line changes looks.
const NEAR: u64 = 256 * 1024;
/// What was written after a kept part is read again at each search; from this much on, the part is made again.
const AFTER: u64 = 2 * 1024 * 1024;

/// What one part of a log gave, so the next search in it does not read it all: where each message is, and a set of
/// bits that says which three-byte pieces its text has (`histindex::bits_of`). The text itself is not kept, but for a message that
/// its own lines alone do not give. Used only for the same file whose bytes look the same (`resources::print`).
#[derive(Serialize, Deserialize)]
struct Kept {
    v: String,
    path: String,
    file: String,
    /// The part's start, and where what is kept ends: lines after `at` are read again.
    start: u64,
    at: u64,
    head: String,
    near: String,
    /// How many messages come after this line, in `items`.
    n: usize,
    #[serde(skip)]
    items: Vec<u8>,
}

fn version() -> String {
    format!("{KEPT_VERSION} {}", crate::update::release().unwrap_or_default())
}

/// What these lines (each with its place in the file) give alone.
fn alone<'a>(lines: impl Iterator<Item = (&'a str, u64)>) -> Vec<Text> {
    let mut p = herdr_core::ConversationParser::new();
    lines.for_each(|(l, at)| p.feed_at(l, Some(at)));
    p.items().iter().filter_map(text).collect()
}

/// `alone` for the lines in `from..to` of the file.
fn alone_at(f: &mut std::fs::File, from: u64, to: u64) -> std::io::Result<Vec<Text>> {
    use std::io::{Read, Seek, SeekFrom};
    f.seek(SeekFrom::Start(from))?;
    let mut d = vec![];
    f.take(to.saturating_sub(from)).read_to_end(&mut d)?;
    let mut at = from;
    let lines: Vec<(std::borrow::Cow<str>, u64)> = d
        .split_inclusive(|c| *c == b'\n')
        .map(|l| {
            let o = at;
            at += l.len() as u64;
            (String::from_utf8_lossy(l.strip_suffix(b"\n").unwrap_or(l)), o)
        })
        .filter(|l| !l.0.is_empty())
        .collect();
    Ok(alone(lines.iter().map(|(l, o)| (&**l, *o))))
}

impl Kept {
    /// The file: a JSON line, then for each message, oldest first: its place (two u64), its number among those its
    /// lines give, the length of its bits and of its `Text` when that is kept (three u32), the bits, the text.
    fn make(path: &Path, range: &tail::Range, end: u64, fixed: bool, all: &Placed<Text>) -> Option<Vec<u8>> {
        // The end of a log still being written: only what no later line can change is kept.
        let at = if fixed { end } else { crate::resources::final_to(path, NEAR, end).ok()?.max(range.start) };
        let (mut items, mut n) = (vec![], 0);
        let mut last: Option<((u64, u64), Vec<Text>)> = None;
        for (t, place) in all.iter().take_while(|x| x.1 .0 < at) {
            if place.1 > at {
                return None;
            }
            if last.as_ref().is_none_or(|l| l.0 != *place) {
                let i = range.offsets.partition_point(|o| *o < place.0);
                let lines = range.lines[i..].iter().zip(&range.offsets[i..]).take_while(|(_, o)| **o < place.1);
                last = Some((*place, alone(lines.map(|(l, o)| (l.as_str(), *o)))));
            }
            let nth = last.as_ref().and_then(|l| l.1.iter().position(|a| a == t));
            let bits = crate::histindex::bits_of(&lower(&t.text));
            let own = if nth.is_none() { serde_json::to_vec(t).ok()? } else { vec![] };
            items.extend(place.0.to_le_bytes());
            items.extend(place.1.to_le_bytes());
            for x in [nth.unwrap_or(0), bits.len(), own.len()] {
                items.extend((x as u32).to_le_bytes());
            }
            items.extend(bits);
            items.extend(own);
            n += 1;
        }
        let (head, near) = crate::resources::print(path, at).ok()?;
        let k = Kept { v: version(), path: path.to_str()?.into(), file: crate::resources::identity(path)?, start: range.start, at, head, near, n, items: vec![] };
        let mut d = serde_json::to_vec(&k).ok()?;
        d.push(b'\n');
        d.extend(items);
        Some(d)
    }

    /// The kept part at `file`, when it fits the log now.
    fn read(file: &Path, path: &Path, end: u64, fixed: bool) -> Option<Kept> {
        let d = std::fs::read(file).ok()?;
        let nl = memchr::memchr(b'\n', &d)?;
        let mut k: Kept = serde_json::from_slice(&d[..nl]).ok()?;
        let fits = k.v == version() && Some(k.path.as_str()) == path.to_str() && k.at <= end && (if fixed { k.at == end } else { end - k.at <= AFTER })
            && Some(&k.file) == crate::resources::identity(path).as_ref() && crate::resources::print(path, k.at).ok() == Some((k.head.clone(), k.near.clone()));
        if !fits {
            return None;
        }
        k.items = d[nl + 1..].to_vec();
        Some(k)
    }

    /// Each message: its place, its number there, its bits, its own text (empty: read it). None: the file is not whole.
    #[allow(clippy::type_complexity, reason = "read in one place")]
    fn entries(&self) -> Option<Vec<((u64, u64), usize, &[u8], &[u8])>> {
        let (mut out, mut rest) = (Vec::with_capacity(self.n), &self.items[..]);
        while !rest.is_empty() {
            let (h, r) = rest.split_at_checked(28)?;
            let long = |i: usize| u64::from_le_bytes(h[i..i + 8].try_into().unwrap_or_default());
            let int = |i: usize| u32::from_le_bytes(h[i..i + 4].try_into().unwrap_or_default()) as usize;
            let (bits, r) = r.split_at_checked(int(20))?;
            let (own, r) = r.split_at_checked(int(24))?;
            out.push(((long(0), long(8)), int(16), bits, own));
            rest = r;
        }
        (out.len() == self.n && out.iter().all(|e| e.2.len().is_power_of_two())).then_some(out)
    }

    /// `run` over this part and the lines after it. None: it does not hold now (nothing was printed).
    fn search(&self, path: &Path, q: &str, size: u64, end: u64, limit: usize, out: &mut JsonLines) -> std::io::Result<Option<Done>> {
        let Some(entries) = self.entries() else { return Ok(None) };
        let (after, _) = tail::read_after(path, self.at, end - self.at + 1, Some(end))?;
        let mut done = Done { before: self.start, size, hits: 0, capped: false };
        if q.is_empty() {
            return Ok(Some(done));
        }
        for (t, at) in found(texts(&after, end)).into_iter().rev() {
            if hit(t, at, q, limit, &mut done, out) {
                return Ok(Some(done));
            }
        }
        let low = lower(q);
        let mut log = std::fs::File::open(path)?;
        for (place, nth, bits, own) in entries.into_iter().rev() {
            if !crate::histindex::may_hold(bits, &low) {
                continue;
            }
            let t = if own.is_empty() { alone_at(&mut log, place.0, place.1)?.into_iter().nth(nth) } else { serde_json::from_slice(own).ok() };
            if t.is_some_and(|t| hit(t, place, q, limit, &mut done, out)) {
                break;
            }
        }
        Ok(Some(done))
    }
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
