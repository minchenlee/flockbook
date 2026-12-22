//! The index of the conversation logs that `history` lists: what each log's list line says, and which logs can hold a
//! typed word, so a list or a search opens only the logs it needs. One file, `<herdr-app home>/flockbook/history.idx`,
//! for the owner only. It holds no message text: a log's title, folder, id and branch (as the list shows them), where
//! its message lines are, and a set of bits that says which three-byte pieces its messages have.
//!
//! An index is never needed for a right answer. A log that changed since (another size or change time) is read again,
//! and the bits only leave out logs that cannot match: what they let through is read and checked.
//!
//! `history` only reads the index. `history --index` (a process of its own, started by a `history` that found logs
//! not in it) makes it, so nobody waits for it.

use crate::history::{self, Session};
use serde::{Deserialize, Serialize};
use std::collections::HashMap;
use std::fs::File;
use std::path::{Path, PathBuf};
use std::time::{Duration, SystemTime};

/// A change to what `history` reads from a log, or to this file's form: older indexes are made again.
const VERSION: u32 = 1;
/// The most bits a log has (a power of two), and the fewest.
const MAX_BITS: usize = 1 << 20;
const MIN_BITS: usize = 1 << 9;
/// Pieces of one word that are looked at: enough to leave out nearly every log without it.
const PROBES: usize = 12;
/// An index that is this much behind (bytes logs grew by) is made again.
const BEHIND: u64 = 1 << 20;
/// No second indexer starts this soon after one.
const AGAIN: Duration = Duration::from_secs(10);
/// A long first run writes what it has this often, so stopping it does not lose the work.
const SAVE: Duration = Duration::from_secs(5);

/// A log's size and change time (nanoseconds since 1970): the same both, the same log.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Stamp {
    pub size: u64,
    pub at: u64,
}

impl Stamp {
    pub fn of(m: &std::fs::Metadata) -> Option<Stamp> {
        let at = m.modified().ok()?.duration_since(SystemTime::UNIX_EPOCH).map(|d| d.as_nanos() as u64).unwrap_or(0);
        Some(Stamp { size: m.len(), at })
    }
}

/// What the list says about a log. None in the index: the log is not a conversation (a side agent's).
#[derive(Serialize, Deserialize, Clone, Debug, PartialEq)]
struct Said {
    id: String,
    cwd: Option<String>,
    title: Option<String>,
    auto: bool,
    branch: Option<String>,
    /// `history::Counts::all`, when the whole log was read.
    counts: Option<[usize; 3]>,
}

/// One log in the index.
#[derive(Clone, Debug)]
pub struct Entry {
    stamp: Stamp,
    /// The messages before this offset (a line start) are in `bits` and `lines`.
    done: u64,
    /// `ends_of` the log up to `done`: a log that was written anew is not taken for one that grew.
    ends: u64,
    /// Where they are in the file, from `base`: offset and length.
    bits: (u64, usize),
    lines: (u64, usize),
    /// Where `Said` (JSON) is in the index's text.
    said: (usize, usize),
}

/// An index that was read: what the list says, and the file, for the parts read when they are needed.
pub struct Index {
    text: String,
    /// By path, as text (hashing a `Path` takes it apart).
    logs: HashMap<String, Entry>,
    file: File,
    base: u64,
}

/// What the index says about one log now.
pub struct Known<'a> {
    index: &'a Index,
    entry: &'a Entry,
    /// The log as it is now is the one in the index.
    pub same: bool,
    size: u64,
}

fn read_at(f: &File, buf: &mut [u8], at: u64) -> std::io::Result<()> {
    #[cfg(unix)]
    return std::os::unix::fs::FileExt::read_exact_at(f, buf, at);
    #[cfg(windows)]
    {
        let mut n = 0;
        while n < buf.len() {
            match std::os::windows::fs::FileExt::seek_read(f, &mut buf[n..], at + n as u64)? {
                0 => return Err(std::io::ErrorKind::UnexpectedEof.into()),
                k => n += k,
            }
        }
        Ok(())
    }
}

fn span(f: &File, at: u64, n: usize) -> std::io::Result<Vec<u8>> {
    let mut b = vec![0; n];
    read_at(f, &mut b, at)?;
    Ok(b)
}

/// A mark of the first and the last bytes before `done`. An agent only adds to a log, so the same ends are the same log.
fn ends_of(f: &File, done: u64) -> std::io::Result<u64> {
    let n = done.min(256);
    let mut b = span(f, 0, n as usize)?;
    b.extend(span(f, done - n, n as usize)?);
    Ok(hash(&b))
}

/// FNV-1a, eight bytes at a time: a check for a file that was cut or mixed up, not against anyone.
fn hash(b: &[u8]) -> u64 {
    let (words, rest) = b.as_chunks::<8>();
    let h = words.iter().fold(0xcbf2_9ce4_8422_2325, |h: u64, w| (h ^ u64::from_le_bytes(*w)).wrapping_mul(0x100_0000_01b3).rotate_left(23));
    rest.iter().fold(h ^ b.len() as u64, |h, &x| (h ^ x as u64).wrapping_mul(0x100_0000_01b3))
}

/// The bit of a three-byte piece in a set of `MAX_BITS`; in a smaller set, its lower part.
fn bit(p: &[u8]) -> usize {
    let n = p[0] as u32 | (p[1] as u32) << 8 | (p[2] as u32) << 16;
    (n.wrapping_mul(0x9e37_79b1) >> 12) as usize & (MAX_BITS - 1)
}

/// The set of the pieces in a log's messages while it is made, at its largest.
struct Bits(Vec<u64>);

/// `Bits` of one short text (in lower case), folded: for `may_hold`.
pub(crate) fn bits_of(low: &str) -> Vec<u8> {
    let mut all: Vec<usize> = low.as_bytes().windows(3).map(bit).collect();
    all.sort_unstable();
    all.dedup();
    let n = (all.len() * 4).next_power_of_two().clamp(64, MAX_BITS);
    let mut b = vec![0u8; n / 8];
    for i in all {
        let i = i & (n - 1);
        b[i / 8] |= 1 << (i % 8);
    }
    b
}

/// False: the text `bits` is of does not have `word` (in lower case). True: it may.
pub(crate) fn may_hold(bits: &[u8], word: &str) -> bool {
    word.as_bytes().windows(3).take(PROBES).all(|p| {
        let i = bit(p) & (bits.len() * 8 - 1);
        bits[i / 8] >> (i % 8) & 1 == 1
    })
}

impl Bits {
    fn new() -> Bits {
        Bits(vec![0; MAX_BITS / 64])
    }
    /// `low`: a message's text in lower case (`str::to_lowercase`), as a search looks at it.
    fn add(&mut self, low: &str) {
        for p in low.as_bytes().windows(3) {
            let b = bit(p);
            self.0[b / 64] |= 1 << (b % 64);
        }
    }
    /// Folded to about four bits or more for each one set.
    fn small(mut self) -> Vec<u8> {
        let set: usize = self.0.iter().map(|w| w.count_ones() as usize).sum();
        let want = (set * 4).next_power_of_two().clamp(MIN_BITS, MAX_BITS);
        while self.0.len() * 64 > want {
            let half = self.0.len() / 2;
            for i in 0..half {
                self.0[i] |= self.0[i + half];
            }
            self.0.truncate(half);
        }
        self.0.iter().flat_map(|w| w.to_le_bytes()).collect()
    }
}

impl Index {
    pub fn path(dir: &Path) -> PathBuf {
        dir.join("history.idx")
    }

    /// The index in `dir`, None when there is none this helper can read.
    pub fn read(dir: &Path) -> Option<Index> {
        let file = File::open(Self::path(dir)).ok()?;
        let mut head = [0u8; 32];
        read_at(&file, &mut head, 0).ok()?;
        let n = |i: usize| u64::from_le_bytes(head[i..i + 8].try_into().unwrap_or_default());
        let (len, sum) = (n(16), n(24));
        if n(0) != mark() || n(8) != file.metadata().ok()?.len() || len > n(8) {
            return None;
        }
        let text = String::from_utf8(span(&file, 32, usize::try_from(len).ok()?).ok()?).ok()?;
        if hash(text.as_bytes()) != sum {
            return None;
        }
        let mut logs = HashMap::with_capacity(text.len() / 256);
        let mut from = 0;
        for line in text.split_terminator('\n') {
            let mut f = line.splitn(10, '\t');
            let mut num = || f.next()?.parse::<u64>().ok();
            let (size, at, done, ends) = (num()?, num()?, num()?, num()?);
            let (bits, lines) = ((num()?, num()? as usize), (num()?, num()? as usize));
            let path = f.next()?;
            let said = f.next()?;
            let end = from + line.len();
            logs.insert(path.to_string(), Entry { stamp: Stamp { size, at }, done, ends, bits, lines, said: (end - said.len(), end) });
            from = end + 1;
        }
        Some(Index { text, logs, file, base: 32 + len })
    }

    /// What it says about the log at `path`, which is now as `now` says. None: not in it, or another log now.
    pub fn get(&self, path: &Path, now: Stamp) -> Option<Known<'_>> {
        let entry = self.logs.get(path.to_str()?)?;
        let same = entry.stamp == now;
        if !same && (now.size < entry.done || File::open(path).and_then(|f| ends_of(&f, entry.done)).ok()? != entry.ends) {
            return None;
        }
        Some(Known { index: self, entry, same, size: now.size })
    }

    /// Whether the logs in `now` are far enough from what is in here for it to be made again.
    pub fn behind<'a>(&self, now: impl Iterator<Item = (&'a Path, Stamp)>) -> bool {
        let (mut n, mut grew) = (0, 0u64);
        for (path, s) in now {
            n += 1;
            match path.to_str().and_then(|p| self.logs.get(p)) {
                Some(e) => grew += if s.size < e.done { BEHIND } else { s.size - e.done },
                None if indexable(path) => return true,
                None => n -= 1,
            }
        }
        // A log that is gone leaves the index too.
        grew >= BEHIND || n < self.logs.len()
    }

    fn part(&self, (at, n): (u64, usize)) -> std::io::Result<Vec<u8>> {
        span(&self.file, self.base + at, n)
    }
}

impl Known<'_> {
    fn said(&self) -> &str {
        &self.index.text[self.entry.said.0..self.entry.said.1]
    }

    /// The log's list line (of the log in the index: only right while `same`). Some(None): not a conversation.
    pub fn session(&self, agent: &'static str, path: &Path, at: i64) -> Option<Option<Session>> {
        let said: Option<Said> = serde_json::from_str(self.said()).ok()?;
        Some(said.map(|s| Session { agent, id: s.id, cwd: s.cwd, title: s.title, at, path: path.to_path_buf(), auto: s.auto, branch: s.branch }))
    }

    /// Its messages, changed files and commands (of the log in the index: only right while `same`).
    pub fn counts(&self) -> Option<[usize; 3]> {
        serde_json::from_str::<Option<Said>>(self.said()).ok()??.counts
    }

    /// False: no message before `rest` has `word` (in lower case). True: one may.
    pub fn may_have(&self, word: &str) -> bool {
        let (at, n) = self.entry.bits;
        let mut b = [0u8];
        word.as_bytes().windows(3).take(PROBES).all(|p| {
            let i = bit(p) & (n * 8 - 1);
            // What cannot be read leaves nothing out.
            read_at(&self.index.file, &mut b, self.index.base + at + i as u64 / 8).is_err() || b[0] >> (i % 8) & 1 == 1
        })
    }

    /// The message lines in the index: where each starts and its length.
    pub fn lines(&self) -> std::io::Result<Vec<(u64, usize)>> {
        let b = self.index.part(self.entry.lines)?;
        Ok(b.as_chunks::<12>().0.iter().map(|c| (u64::from_le_bytes([c[0], c[1], c[2], c[3], c[4], c[5], c[6], c[7]]), u32::from_le_bytes([c[8], c[9], c[10], c[11]]) as usize)).collect())
    }

    /// The part of the log after the messages in the index: what was written since, or a last line with no newline.
    pub fn rest(&self) -> (u64, u64) {
        (self.entry.done, self.size)
    }
}

/// The first bytes of an index: this helper's own. Another release reads logs its own way.
fn mark() -> u64 {
    hash(format!("flockbook history {VERSION} {}", crate::update::release().unwrap_or_default()).as_bytes())
}

fn indexable(path: &Path) -> bool {
    path.to_str().is_some_and(|p| !p.contains(['\t', '\n']))
}

/// One log's part of a new index.
struct Made {
    line: String,
    bits: Vec<u8>,
    lines: Vec<u8>,
}

/// Reads one log for the index: its list line, and its messages (those a search reads: `QUERY_BYTES` at most).
fn make(agent: &'static str, path: &Path, stamp: Stamp) -> Option<Made> {
    let s = history::session_of(agent, path, SystemTime::UNIX_EPOCH);
    let mut said = s.map(|s| Said { id: s.id, cwd: s.cwd, title: s.title, auto: s.auto, branch: s.branch, counts: None });
    let (mut bits, mut lines, mut counts) = (Bits::new(), vec![], history::Counts::default());
    let from = stamp.size.saturating_sub(history::QUERY_BYTES);
    let from = if from == 0 { 0 } else { crate::tail::read_after(path, from, 1, None).ok()?.1 };
    // A log that is not a conversation is never searched.
    let done = if said.is_none() { stamp.size } else {
        crate::tail::each_line(path, from, stamp.size, |l, at| {
            if !history::may_be_message(agent, l) && !history::may_be_call(agent, l) {
                return;
            }
            let Ok(v) = serde_json::from_str(l) else { return };
            let text = history::message_text(agent, &v);
            counts.look(agent, &v, text.is_some());
            if let Some(t) = text {
                bits.add(&t.to_lowercase());
                lines.extend(at.to_le_bytes());
                lines.extend((l.len() as u32).to_le_bytes());
            }
        }).ok()?
    };
    if let Some(s) = said.as_mut().filter(|_| from == 0 && done == stamp.size && stamp.size <= history::COUNT_BYTES) {
        s.counts = Some(counts.all());
    }
    let ends = ends_of(&File::open(path).ok()?, done).ok()?;
    let line = format!("{}\t{}\t{done}\t{ends}\t@\t{}\t{}\n", stamp.size, stamp.at, path.to_str()?, serde_json::to_string(&said).ok()?);
    Some(Made { line, bits: bits.small(), lines })
}

/// Makes the index in `dir` for the logs under the two folders: what the index there already says about a log that
/// did not change is taken as it is. One at a time: while another does it, nothing is done.
pub fn update(dir: &Path, claude: &Path, codex: &Path) -> std::io::Result<()> {
    let lock = File::create(dir.join("history.lock"))?;
    if lock.try_lock().is_err() {
        return Ok(());
    }
    let logs: Vec<_> = history::all_logs(claude, codex).into_iter().filter(|l| indexable(&l.path)).collect();
    let old = Index::read(dir);
    let mut made: Vec<Option<Made>> = vec![];
    let mut saved = std::time::Instant::now();
    history::in_order(logs.len(), 2, |i| {
        let l = &logs[i];
        let kept = old.as_ref().and_then(|o| Some((o, o.logs.get(l.path.to_str()?).filter(|e| e.stamp == l.stamp)?)));
        let kept = kept.and_then(|(o, e)| {
            let line = format!("{}\t{}\t{}\t{}\t@\t{}\t{}\n", l.stamp.size, l.stamp.at, e.done, e.ends, l.path.to_str()?, &o.text[e.said.0..e.said.1]);
            Some(Made { line, bits: o.part(e.bits).ok()?, lines: o.part(e.lines).ok()? })
        });
        kept.or_else(|| make(l.agent, &l.path, l.stamp))
    }, |m| {
        made.push(m);
        if saved.elapsed() > SAVE {
            write(dir, &made);
            saved = std::time::Instant::now();
        }
        true
    });
    write(dir, &made);
    Ok(())
}

fn write(dir: &Path, made: &[Option<Made>]) {
    let (mut text, mut at) = (String::new(), 0u64);
    for m in made.iter().flatten() {
        let (b, l) = (m.bits.len(), m.lines.len());
        text += &m.line.replacen('@', &format!("{at}\t{b}\t{}\t{l}", at + b as u64), 1);
        at += (b + l) as u64;
    }
    let mut d = Vec::with_capacity(32 + text.len() + at as usize);
    for n in [mark(), 32 + text.len() as u64 + at, text.len() as u64, hash(text.as_bytes())] {
        d.extend(n.to_le_bytes());
    }
    d.extend(text.as_bytes());
    for m in made.iter().flatten() {
        d.extend(&m.bits);
        d.extend(&m.lines);
    }
    crate::locate::write_bytes(&d, Some(&Index::path(dir)));
}

/// Starts `history --index` as a process of its own and does not wait for it. Not when one started just now.
pub fn start(dir: &Path) {
    // `config::dir` is `<home>/flockbook`.
    let Some(home) = dir.parent() else { return };
    let lately = std::fs::metadata(dir.join("history.lock")).and_then(|m| m.modified()).ok().and_then(|t| t.elapsed().ok()).is_some_and(|d| d < AGAIN);
    let Ok(me) = std::env::current_exe() else { return };
    if lately || !dir.is_dir() {
        return;
    }
    let null = std::process::Stdio::null;
    let mut c = std::process::Command::new(me);
    c.args(["history", "--index", "--home"]).arg(home).stdin(null()).stdout(null()).stderr(null());
    // Its own group: what stops this helper does not stop it.
    #[cfg(unix)]
    std::os::unix::process::CommandExt::process_group(&mut c, 0);
    let _ = c.spawn();
}

/// Removes the index (History was turned off).
pub fn forget(dir: &Path) {
    let _ = std::fs::remove_file(Index::path(dir));
    let _ = std::fs::remove_file(dir.join("history.lock"));
}
