// The chat's find bar: the hits of one `search` (docs/protocol.md `hit`), read in parts newest first, and the
// match shown. Pure: chat.js asks the helper and draws; the node tests drive this as it is.
//
// Matches are counted newest first: 1 is the match nearest the end of the chat, and the count stays the same while
// older parts come in. Next (Enter, ⌘G) goes to an older match, Previous (⇧Enter, ⇧⌘G) to a newer one.

export const LIMIT = 500;

// A new search for `q` (trimmed; an empty one finds nothing and asks nothing). `gen`: a number for this search, so
// an answer for an earlier query, agent or log is dropped.
export function newFind(q, gen = 0) {
  const query = String(q ?? "").trim();
  return { q: query, gen, hits: [], matches: [], cur: 0, path: null, before: null, size: 0,
    more: query !== "", capped: false, error: null, started: false };
}

// Where the next part reads: { before, path } (before null: the log's end; the first part). Null when done.
export function searchFrom(s) {
  if (!s.q || !s.more || s.error) return null;
  return s.started ? { before: s.before, path: s.path } : { before: null, path: null };
}

// Applies one `search` answer. `from`: what searchFrom gave for it. Returns how many matches came.
export function applySearch(s, answer, from) {
  const want = searchFrom(s);
  if (!want || !from || want.before !== from.before || want.path !== from.path) return 0;
  if (answer.error) { s.error = answer.error; s.more = false; return 0; }
  const end = answer.end ?? {};   // the answer's last line (sidecar.js parseAnswer)
  if (s.started && end.path !== s.path) { s.more = false; return 0; }
  const hits = answer.lines.filter((l) => l.type === "hit" && Array.isArray(l.at) && l.at.length);
  let n = 0;
  all: for (const h of hits) {
    s.hits.push(h);
    // Newest first in the message too: its last match is the nearest the end.
    for (let i = h.at.length - 1; i >= 0; i--) {
      if (s.matches.length >= LIMIT) { s.capped = true; break all; }
      s.matches.push({ row: h.row, k: h.k, start: h.at[i][0], end: h.at[i][1], hit: h }); n++;
    }
  }
  s.started = true;
  s.path = end.path ?? null;
  s.before = Number.isInteger(end.before) ? end.before : 0;
  s.size = Number.isInteger(end.size) ? end.size : s.size;
  if (end.capped) s.capped = true;
  s.more = Boolean(end.more) && !s.capped && s.before > 0 && s.path !== null;
  return n;
}

// How much of the log is read, 0 to 1.
export function progress(s) {
  if (!s.more) return 1;
  if (!s.started || !s.size) return 0;
  return Math.max(0, Math.min(1, 1 - s.before / s.size));
}

// The count as the bar shows it: "3 / 120", "3 / 500+", "No results", "" with no query. `searching`: the percent,
// while parts are left ("Searching… 42%").
export function label(s) {
  if (!s.q) return { count: "", searching: "" };
  const searching = s.more ? `Searching… ${Math.floor(progress(s) * 100)}%` : "";
  if (!s.matches.length) return { count: s.more ? "" : s.error ? "Search failed" : "No results", searching };
  const total = `${s.matches.length}${s.capped ? "+" : ""}`;
  // Counted from the top of the chat (the oldest is 1), as it reads, once all of them are known; while the search
  // still goes on (or stopped at the cap) the total is not, and the newest is 1.
  const n = s.more || s.capped ? s.cur + 1 : s.matches.length - s.cur;
  return { count: `${n} / ${total}`, searching };
}

// The match shown, or null.
export const current = (s) => s.matches[s.cur] ?? null;

// Next (dir 1: older) or Previous (dir -1: newer). Wraps around once the whole log is read; before that it stops
// at the oldest match found so far.
export function step(s, dir) {
  const n = s.matches.length;
  if (!n) return null;
  let i = s.cur + (dir < 0 ? -1 : 1);
  if (i >= n) i = s.more ? n - 1 : 0;
  if (i < 0) i = s.more ? 0 : n - 1;
  s.cur = i;
  return current(s);
}

// The marks for one row: [{ start, end, current }], UTF-16 offsets into its `text`.
export function marksFor(s, rowId) {
  if (!s?.matches.length) return null;
  const c = current(s);
  const out = [];
  for (const m of s.matches) if (m.row === rowId) out.push({ start: m.start, end: m.end, current: m === c });
  return out.length ? out : null;
}
