// The chat's rows for one agent, kept in step with the sidecar's `feed` answers.
export function emptyFeed(address) {
  return { address, rows: [], tail: [], older: [], start: null, olderStart: null, first: false,
    cursor: null, path: null, size: null, agent: null, model: null, error: null, loaded: false, win: null, gen: 0 };
}

// The chats read last, so a chat view made again (another screen or layout) shows its messages at once and reads on
// from there. Module code is shared by every view; each view gets its own copy of the state.
const KEPT_MAX = 24;
const kept = new Map();
export function keepFeed(f) {
  kept.delete(f.address);
  kept.set(f.address, { ...f, rows: liveRows(f), win: null, busy: null });
  while (kept.size > KEPT_MAX) kept.delete(kept.keys().next().value);
}
export const keptFeed = (address) => (kept.has(address) ? { ...kept.get(address) } : null);
export const dropFeed = (address) => kept.delete(address);
export const forgetFeeds = () => kept.clear();   // for tests

// `rows` is what the chat draws: the older rows read on scroll-up, then the tail the feed keeps current. With a
// jump window open (a search hit older than what is loaded), the window's rows instead: a part of the log away from
// the tail, read with `feed --before` and `feed --after` until it reaches the tail (docs/protocol.md `newer`).
// `win`: { rows, start, first, end }: where its first line starts, whether that is the log's first row, and where the
// next `--after` reads on.
function join(state) { state.rows = state.win ? state.win.rows : state.older.concat(state.tail); }
// The rows that end with the agent's newest one, whatever the chat draws (cards, Since you left).
export function liveRows(state) { return state.win ? state.older.concat(state.tail) : state.rows; }
function dropOlder(state) { state.older = []; state.olderStart = null; state.first = false; }
// A cursor's first field: the row id scheme ("2": Codex, Grok and Cursor ids from line offsets). Another one means
// the older rows read before were named another way.
const cursorV = (c) => (typeof c === "string" && c.includes(".") ? c.split(".")[0] : null);

// `gen` goes up when the log is another one (another path, a rewrite, other row ids): a page asked for before
// that (`gen` then, given to applyOlder, openWindow and applyNewer) is of the old log and is dropped.
const stale = (state, gen) => gen !== undefined && gen !== state.gen;

// Where the next `feed --before` reads up to; null when the log's first row is already shown.
export function olderFrom(state) {
  if (state.win) return state.win.first || !state.path ? null : state.win.start;
  if (state.first || !state.path || state.start === null || state.start === 0) return null;
  return state.olderStart ?? state.start;
}

// Applies a `feed --before` answer. Returns how many rows went on top (0 for none).
export function applyOlder(state, answer, before, gen) {
  if (answer.error || stale(state, gen)) return 0;
  const head = answer.lines.find((l) => l.type === "older");
  if (!head || head.path !== state.path || before !== olderFrom(state)) return 0;
  const have = new Set(state.rows.map((r) => r.id));
  const add = answer.lines.filter((l) => l.type === "row" && !have.has(l.id));
  if (state.win) {
    state.win.rows = add.concat(state.win.rows);
    state.win.start = head.start; state.win.first = head.start === 0;
  } else {
    state.older = add.concat(state.older);
    state.olderStart = head.start; state.first = head.start === 0;
  }
  join(state);
  return add.length;
}

// Opens the jump window with a `feed --before <upto>` answer: the page that ends with a search hit's message (its
// `upto`, the next line's offset). A page that reaches the tail joins it at once. False when nothing came.
export function openWindow(state, answer, upto, gen) {
  if (answer.error || stale(state, gen) || !state.path || state.start === null) return false;
  const head = answer.lines.find((l) => l.type === "older");
  const rows = answer.lines.filter((l) => l.type === "row");
  if (!head || head.path !== state.path || !rows.length) return false;
  state.win = { rows, start: head.start, first: head.start === 0, end: upto };
  if (upto >= state.start) joinTail(state);
  join(state);
  return true;
}

// Where the window's next `feed --after` reads: { after, until } (until: the tail's start, so the two meet).
// Null with no window open.
export function newerFrom(state) {
  if (!state.win || !state.path || state.start === null) return null;
  return { after: state.win.end, until: state.start };
}

// Applies a `feed --after` answer under the window. Returns how many rows went under it. Once the window reaches
// the tail's start (looked at now: the tail can move while the answer comes), the two become one: the window's
// rows are the older rows, the tail goes on under them, and the window is closed.
export function applyNewer(state, answer, after, gen) {
  if (!state.win || answer.error || stale(state, gen)) return 0;
  const head = answer.lines.find((l) => l.type === "newer");
  if (!head || head.path !== state.path || after !== state.win.end) return 0;
  const have = new Set(state.win.rows.map((r) => r.id));
  const add = answer.lines.filter((l) => l.type === "row" && !have.has(l.id));
  state.win.rows = state.win.rows.concat(add);
  state.win.end = Math.max(state.win.end, head.end);
  if (state.start !== null && state.win.end >= state.start) joinTail(state);
  join(state);
  return add.length;
}

// The window's rows become the older rows over the tail. A row both have stays the tail's (the window's copy goes),
// so the rows above keep their places.
function joinTail(state) {
  const w = state.win;
  const inTail = new Set(state.tail.map((r) => r.id));
  state.older = w.rows.filter((r) => !inTail.has(r.id));
  state.olderStart = w.start; state.first = w.first;
  state.win = null;
}

// Back to newest: closes the window; the chat draws the older rows and the tail again.
export function closeWindow(state) {
  if (!state.win) return false;
  state.win = null;
  join(state);
  return true;
}

// Applies one `feed` answer (parsed by sidecar.parseAnswer). Returns the index of the first row that changed,
// or -1 when nothing changed.
export function applyFeed(state, answer) {
  if (answer.error) {
    const changed = !state.error || state.error.code !== answer.error.code;
    state.error = answer.error; state.loaded = true;
    if (answer.error.code === "protocol" || answer.error.code === "no-sidecar") { state.gen++; state.tail = []; dropOlder(state); state.win = null; join(state); state.cursor = null; }
    return changed ? 0 : -1;
  }
  const hadError = Boolean(state.error);
  state.error = null; state.loaded = true;
  let changedAt = -1, splice = null;
  const rows = [];
  for (const l of answer.lines) {
    if (l.type === "log") {
      const was = cursorV(state.cursor), now = cursorV(l.cursor);
      const renamed = was !== null && now !== null && was !== now;
      // The same log, rewritten shorter: what was read of it before is not this log.
      const rewritten = l.path === state.path && Number.isInteger(l.size) && Number.isInteger(state.size) && l.size < state.size;
            if (l.path !== state.path || renamed || rewritten) state.gen++;
      if (rewritten && state.win) { state.win = null; changedAt = 0; }
      if (l.path !== state.path || (l.start ?? null) !== state.start || renamed || rewritten) {
        if ((l.path !== state.path || renamed) && state.win) { state.win = null; changedAt = 0; }
        if (l.path !== state.path) { state.tail = []; changedAt = 0; }
        if (state.older.length && !state.win) changedAt = 0;
        dropOlder(state);
      }
      state.start = l.start ?? null;
      state.path = l.path ?? null; state.size = Number.isInteger(l.size) ? l.size : null; state.agent = l.agent ?? state.agent; state.cursor = l.cursor ?? null;
      if (l.model) state.model = l.model;
    } else if (l.type === "splice") splice = l;
    else if (l.type === "row") rows.push(l);
  }
  if (splice) {
    const at = Math.max(0, Math.min(splice.at, state.tail.length));
    state.tail = state.tail.slice(0, at).concat(rows);
    // With the window open the tail is not drawn: nothing on screen changed.
    const shown = state.older.length + at;
    if (!state.win) changedAt = changedAt === -1 ? shown : Math.min(changedAt, shown);
  }
  join(state);
  return hadError && changedAt === -1 ? 0 : changedAt;
}
