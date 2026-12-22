// The "history" view: the conversations Claude Code and Codex kept on this computer (the helper's `history`,
// docs/protocol.md). The list on the left (a search field, this folder or all, the agent, pinned ones, by day,
// runs no one sat at folded), the picked one on the right: its messages, read only, with Resume (a new tab that
// runs the agent's own resume command in the conversation's folder), Fork (Claude Code: a new conversation from
// this one), Copy ID and Pin. A search opens the preview where the words are. Nothing is read while the screen is
// not shown, and nothing at all with the setting History off.
import { div, svg } from "gpui-kit";
import { v_flex, h_flex, Input, InputState, v_virtual_list, VirtualListScrollHandle, Scrollbar } from "gpui-base";
import { theme, spaces, agents, run, notify, shared, setShared, appHome, readTextFile, writeTextFile } from "herdr";
import * as sidecar from "./sidecar.js";
import { setting } from "./config.js";
import { icon, watchEdge, noteWindowHeight, viewOnScreen, windowUp, showScreen, openTab, tabLabel } from "./state.js";
import { startTop, BAR_H } from "./top.js";
import { now, typingWait } from "./timing.js";
import { markdownView, MARK } from "./mdblocks.js";
import { bubbleWidth, bubbleTextWidth, BUBBLE_PAD_X, BUBBLE_PAD_Y, BUBBLE_GAP, CHIP_H, IMAGES_FS } from "./metrics.js";

const NAMES = { claude: "Claude Code", codex: "Codex" };
// Each agent's mark in the list: a letter on its own colour.
export const LIST_W = 340, ROW_H = 52, MATCH_ROW_H = 68, HEAD_H = 30, FOLD_H = 34, MORE_H = 40, RELOAD_MS = 30_000;
// Typing waits this long before the helper searches the messages (each key does not start a search): at most. Once
// a search was quick (the helper's index is made), the next waits less (timing.js `typingWait`).
export const SEARCH_MS = 350;
// How often the screen looks whether it came up, or typing stopped.
export const BEAT_MS = 60;
// A search asks the helper for this many logs at a time, so what is found shows while the rest is read.
export const SCAN = 100;
// The list's first length, and how many more "Show older" adds (the helper takes up to MAX_LIMIT).
export const PAGE = 200, MAX_LIMIT = 1000;
// The preview's text size over the chat's default 16 px, and its widest line (a longer one is hard to read).
export const PREVIEW_K = 13.5 / 16;
export const TEXT_W = 720;
// "Copied" on the button for this long.
export const COPIED_MS = 2000;
export const historyOn = () => setting("history") === "on";
// The conversations pinned to the list's top (Flockbook's own file: the logs are never written).
export const pinsPath = () => `${appHome()}/flockbook/history-pins.json`;

// "Today", "Yesterday", else "Mon 12 Jan" (with the year when it is another one).
export function dayOf(ms, now = Date.now()) {
  const d = new Date(ms), n = new Date(now);
  const day = (x) => new Date(x.getFullYear(), x.getMonth(), x.getDate()).getTime();
  const diff = Math.round((day(n) - day(d)) / 86_400_000);
  if (diff <= 0) return "Today";
  if (diff === 1) return "Yesterday";
  return d.toLocaleDateString("en-GB", { weekday: "short", day: "numeric", month: "short", ...(d.getFullYear() === n.getFullYear() ? {} : { year: "numeric" }) });
}
// "14:05".
export const timeOf = (ms) => { const d = new Date(ms); return `${String(d.getHours()).padStart(2, "0")}:${String(d.getMinutes()).padStart(2, "0")}`; };
// "~/w/app" for a path under the home folder (as far as the path itself shows it), and only its end when long.
export function shortFolder(path) {
  const p = String(path ?? "").replace(/^\/(Users|home)\/[^/]+/, "~");
  return p.length > 40 ? `…${p.slice(-39)}` : p;
}
// The folder's own name ("app" for /Users/min/w/app), "~" for the home folder: what tells projects apart.
export function projectName(path) {
  const p = String(path ?? "").replace(/\/+$/, "");
  if (!p) return "";
  if (/^\/(Users|home)\/[^/]+$/.test(p)) return "~";
  return p.slice(p.lastIndexOf("/") + 1) || p;
}
export const titleOf = (s) => s.title || `(no message) ${String(s.id).slice(0, 8)}`;
// "42 min", "3 h 5 min", "2 days": how long a conversation went on.
export function lengthOf(ms) {
  const m = Math.floor(ms / 60_000);
  if (!(m >= 1)) return null;
  if (m < 60) return `${m} min`;
  if (m < 24 * 60) return m % 60 ? `${Math.floor(m / 60)} h ${m % 60} min` : `${m / 60} h`;
  const d = Math.round(m / (24 * 60));
  return d === 1 ? "1 day" : `${d} days`;
}

// The typed words, case ignored.
export const wordsOf = (q) => String(q ?? "").toLowerCase().split(/\s+/).filter(Boolean);
// Where the words are in `text`: [{ start, end, current }] (offsets in the text, for markdownView's marks).
export function hitMarks(text, words, current = false) {
  const low = String(text ?? "").toLowerCase(), out = [];
  for (const w of words) {
    for (let i = low.indexOf(w); i >= 0 && w; i = low.indexOf(w, i + w.length)) out.push({ start: i, end: i + w.length, current });
  }
  return out.sort((a, b) => a.start - b.start);
}
// What you typed, as the preview shows it: the "[Image #4]" stand-ins Claude Code writes for pasted pictures left
// out (counted under the bubble, as the chat does when it shows no pictures).
export function imagesOut(text) {
  const t = String(text ?? ""), n = (t.match(/\[Image #\d+\]/g) ?? []).length;
  return { text: n ? t.replace(/\[Image #\d+\][ \t]*/g, "").replace(/\n{3,}/g, "\n\n").trim() : t, images: n };
}
// A match line cut around the first word found: { pre, hit, post }, `pre` at most PRE characters so the word shows.
export function snippetParts(text, words, PRE = 24) {
  const t = String(text ?? ""), low = t.toLowerCase();
  let at = -1, len = 0;
  for (const w of words) { const i = low.indexOf(w); if (i >= 0 && (at < 0 || i < at)) { at = i; len = w.length; } }
  if (at < 0) return { pre: "", hit: "", post: t };
  const cut = t.slice(0, at), pre = cut.length > PRE ? `…${cut.slice(-PRE).trimStart()}` : cut;
  // The spaces next to the word kept as spaces that do not collapse at the edge of their box.
  return { pre: pre.replace(/ $/, "\u00a0"), hit: t.slice(at, at + len), post: t.slice(at + len).replace(/^ /, "\u00a0") };
}

// The conversations open in a tab now: { path → terminal } from the helper's `glance` (each agent's log on this
// computer), and the tab that terminal is in. Resume on one of them would start a second agent on the same log.
export function openMap(glanceLines) {
  const m = new Map();
  for (const l of glanceLines ?? []) if (l.type === "glance" && l.path && l.terminal) m.set(l.path, l.terminal);
  return m;
}
export function openTabOf(session, open) {
  const terminal = open?.get(session?.path);
  if (!terminal) return null;
  const a = agents().find((x) => String(x.address ?? "").replace(/^hc:/, "") === terminal);
  if (!a) return null;
  for (const sp of spaces()) {
    const tab = (sp.tabs ?? []).find((t) => t.id === a.tab);
    if (tab) return { space: sp.id, tab, name: tabLabel(tab) };
  }
  return null;
}

// The sessions to list: those whose title, folder or id has every typed word (case ignored).
export function filtered(sessions, typed) {
  const words = wordsOf(typed);
  if (!words.length) return sessions;
  return sessions.filter((s) => { const hay = `${s.title ?? ""} ${s.cwd ?? ""} ${s.id} ${NAMES[s.agent] ?? s.agent}`.toLowerCase(); return words.every((w) => hay.includes(w)); });
}
// [{ day, items }] in the order given (newest first).
export function byDay(sessions, now = Date.now()) {
  const out = [];
  for (const s of sessions) {
    const day = dayOf(s.at, now);
    if (out.at(-1)?.day !== day) out.push({ day, items: [] });
    out.at(-1).items.push(s);
  }
  return out;
}
// The list's rows, in order: [{ kind: "head", day } | { kind: "row", s } | { kind: "fold", day, n, open } | { kind: "more" }].
// Pinned ones first; then by day, the runs no one sat at (`auto`) folded at the end of their day (`fold`: not
// while searching), and "Show older" when the list stopped at its length.
export function listRows(sessions, { now = Date.now(), pins = [], open = new Set(), fold = true, more = false } = {}) {
  const out = [];
  const pinned = new Set(pins.map((p) => p.path));
  if (pins.length) { out.push({ kind: "head", day: "Pinned" }); for (const s of pins) out.push({ kind: "row", s }); }
  for (const g of byDay(sessions.filter((s) => !pinned.has(s.path)), now)) {
    out.push({ kind: "head", day: g.day });
    const people = fold ? g.items.filter((s) => !s.auto) : g.items, runs = fold ? g.items.filter((s) => s.auto) : [];
    for (const s of people) out.push({ kind: "row", s });
    if (runs.length) {
      out.push({ kind: "fold", day: g.day, n: runs.length, open: open.has(g.day) });
      if (open.has(g.day)) for (const s of runs) out.push({ kind: "row", s });
    }
  }
  if (more) out.push({ kind: "more" });
  return out;
}
export const rowHeight = (r) => (r.kind === "head" ? HEAD_H : r.kind === "fold" ? FOLD_H : r.kind === "more" ? MORE_H : r.s.match ? MATCH_ROW_H : ROW_H);

// The folder "This folder" means: the shown workspace's.
export const thisFolder = () => spaces().find((s) => s.active)?.folder ?? null;

// The palette's pick of a conversation: the History screen shows it (another copy of this mod reads it there).
const KEY_PICK = "flockbook.history.pick";
export function pickSession(path) { setShared(KEY_PICK, path); showScreen("history"); }

// A new tab that runs `argv` (the agent's own command) in the conversation's folder. False when there is none.
export function openIn(session, argv) {
  if (!Array.isArray(argv) || !argv.length) return false;
  run("tab.new", { ...(session.cwd ? { folder: session.cwd } : {}), argv, focus: true });
  showScreen("chat");
  return true;
}

// The pinned conversations, as they were when pinned (so one older than the list still shows). [] when none.
export async function readPins() {
  let text = null;
  try { text = await readTextFile(pinsPath()); } catch { text = null; }
  try { const a = JSON.parse(text ?? "[]"); return { text, pins: Array.isArray(a) ? a.filter((s) => s && typeof s.path === "string") : [] }; }
  catch { return { text, pins: [] }; }
}
const PIN_KEYS = ["agent", "id", "cwd", "title", "at", "path", "resume", "fork", "branch"];
export async function writePins(pins, was) {
  const text = JSON.stringify(pins.map((s) => Object.fromEntries(PIN_KEYS.map((k) => [k, s[k] ?? null]))), null, 2) + "\n";
  try { await writeTextFile(pinsPath(), text, was); return text; } catch { return null; }
}

export class HistoryView {
  constructor(cx) {
    this.top = {}; startTop(cx, this.top, "history");
    this.sessions = []; this.error = null; this.loaded = 0; this.loading = false;
    this.scope = "all"; this.agent = null; this.picked = null; this.preview = null; this.copied = null;
    this.limit = PAGE; this.more = false; this.total = null;
    this.open = new Map();     // the conversations open in a tab now (openMap)
    this.found = null;         // { query, scope, folder, agent, sessions, done }: the helper's search of the messages too
    this.progress = null;      // { done, total }: how far the search read
    this.folds = new Set();    // the days whose runs no one sat at are shown
    this.pins = []; this.pinsText = null;
    this.hitAt = 0; this.from = null;   // the preview: which hit, and the first message drawn (null: the hit's)
    this.scroll = VirtualListScrollHandle.new();
    this.typedAt = 0;
    this.input = InputState.new({ placeholder: "Search titles, folders and messages" });
    this.input.on("change", (_e, cx) => { this.typedAt = Date.now(); cx.notify?.(); });
    // Enter: what the first button does (Go to tab, else Resume). ⌘Enter is Fork (on_key_down).
    this.input.on("submit", (_e, cx) => { if (Date.now() - (this.forkedAt ?? 0) > 100) this.primary(cx); });
    try { this.input.focus(); } catch { /* focused on the first click */ }
    cx?.spawn?.(async (cx) => { const r = await readPins(); this.pins = r.pins; this.pinsText = r.text; cx?.notify?.(); });
    this.took = null;   // how long the last search took, in ms
    cx?.timer?.every?.(1000, (cx) => this.tick(cx));
    cx?.timer?.every?.(BEAT_MS, (cx) => this.beat(cx));
  }

  // Coming on screen reads the list at once (when it is due), and a search starts as soon as typing stops: neither
  // waits for the next tick.
  beat(cx) {
    const up = historyOn() && viewOnScreen("history") !== false && windowUp();
    if (up && !this.up) cx?.spawn?.((cx) => this.tick(cx));
    this.up = up;
    if (up) this.searchDue(cx);
  }

  // Read only while the screen is shown, again each half minute, and at once when the scope changes.
  async tick(cx, force = false) {
    if (!historyOn()) return;
    this.searchDue(cx);
    if (this.loading) { this.again ||= force; return; }   // a choice made while reading: read again after it
    // "This folder" follows the shown workspace: another one is read at once.
    if (!force && this.scope === "folder" && this.loaded && thisFolder() !== this.folderRead && viewOnScreen("history") !== false) force = true;
    if (!force && (viewOnScreen("history") === false || !windowUp() || Date.now() - this.loaded < RELOAD_MS)) return;
    this.loading = true;
    try {
      if (!(await sidecar.hasCommand("history"))) { this.error = "Update the Flockbook helper to see the history."; return; }
      const folder = this.scope === "folder" ? thisFolder() : null;
      const r = await sidecar.history(folder, this.limit, null, { agent: this.agent });
      this.folderRead = folder;
      this.error = r.error ? r.error.message ?? "The history could not be read." : null;
      if (!r.error) {
        // An older helper has no --agent: its list is taken down to the agent here.
        this.sessions = r.lines.filter((l) => l.type === "session" && l.path && (!this.agent || l.agent === this.agent));
        const listed = r.lines.find((l) => l.type === "listed");
        this.more = listed ? listed.more === true : this.sessions.length >= this.limit;
        this.total = listed?.total ?? null;
      }
      this.loaded = Date.now();
      cx?.notify?.();   // the list shows now; which ones are open in a tab comes after
      if (await sidecar.hasCommand("glance")) {
        const g = await sidecar.glance();
        if (!g.error) this.open = openMap(g.lines);
      }
    } finally { this.loading = false; cx?.notify?.(); }
    if (this.again) { this.again = false; await this.tick(cx, true); }
  }

  // The typed words searched in the messages too, by the helper, once typing stops (SEARCH_MS).
  searchDue(cx, now = Date.now()) {
    const q = this.input.value().trim();
    if (!q || this.searching || now - this.typedAt < typingWait(this.took, SEARCH_MS) || this.foundFor(q)) return;
    cx?.spawn?.((cx) => this.search(cx, q));
  }
  // The search, SCAN logs at a time: what is found shows at once, with how far it read. Stop ends it.
  async search(cx, q) {
    const token = {};
    this.searching = token;
    const scope = this.scope, folder = scope === "folder" ? thisFolder() : null, agent = this.agent;
    const f = { query: q, scope, folder, agent, sessions: [], done: false };
    this.found = f; this.progress = null; this.hitAt = 0; this.from = null;
    const t0 = now();
    try {
      for (let from = 0; ;) {
        const r = await sidecar.history(folder, PAGE, q, { agent, from, scan: SCAN });
        if (this.searching !== token) return;   // stopped, or another search began
        if (r.error) { f.sessions = null; break; }
        const got = r.lines.filter((l) => l.type === "session" && l.path && (!agent || l.agent === agent));
        // An older helper has no --query: its list has no `match`, and the titles alone are searched here.
        if (!got.every((l) => "match" in l)) { f.sessions = null; break; }
        f.sessions.push(...got.slice(0, PAGE - f.sessions.length));
        const scanned = r.lines.find((l) => l.type === "scanned");
        // An older helper has no --scan: it answered for every log at once.
        if (!scanned || scanned.next >= scanned.total || f.sessions.length >= PAGE) break;
        this.progress = { done: scanned.next, total: scanned.total };
        from = scanned.next;
        // Other words are typed by now: the rest of this search is for nobody. Typed again, it starts anew.
        if (this.input.value().trim() !== q) { this.found = null; return; }
        cx?.notify?.();
      }
      f.done = true;
    } finally {
      this.took = now() - t0;
      if (this.searching === token) { this.searching = null; this.progress = null; }
      cx?.notify?.();
    }
  }
  // Stops the search: what it found so far stays.
  stopSearch(cx) {
    this.searching = null; this.progress = null;
    if (this.found) this.found.done = true;
    cx?.notify?.();
  }

  // The search found is for this text, this scope, this agent and (with "This folder") the shown workspace's folder now.
  foundFor(q) {
    const f = this.found;
    return Boolean(f) && f.query === q && f.scope === this.scope && f.agent === this.agent && (this.scope !== "folder" || f.folder === thisFolder());
  }
  // The words of the search whose results are shown, [] when none is.
  words() {
    const q = this.input.value().trim();
    return q && this.foundFor(q) && this.found.sessions ? wordsOf(q) : [];
  }

  shown() {
    // A pick from the palette: taken once; the search and the folder choice are cleared so it is in the list.
    const pick = shared(KEY_PICK);
    if (pick) { setShared(KEY_PICK, null); this.picked = pick; this.input.set_value(""); this.scope = "all"; this.agent = null; this.loaded = 0; }
    const q = this.input.value().trim();
    if (q && this.foundFor(q) && this.found.sessions) return this.found.sessions;
    return filtered(this.sessions, q);
  }
  // The pins in the list: none while searching, only the chosen agent's.
  shownPins() { return this.input.value().trim() ? [] : this.pins.filter((p) => !this.agent || p.agent === this.agent); }
  rows() {
    const searching = Boolean(this.input.value().trim()), pins = this.shownPins();
    return listRows(this.shown(), { pins, open: this.folds, fold: !searching, more: !searching && this.more && this.limit < MAX_LIMIT });
  }
  // Back to the chat (Esc, or the button): a search typed is cleared first.
  back(cx) {
    if (this.input.value()) { this.input.set_value(""); this.searching = null; this.progress = null; cx?.notify?.(); return; }
    showScreen("chat");
  }
  current() {
    const list = this.shown(), pins = this.shownPins();
    return pins.find((s) => s.path === this.picked) ?? list.find((s) => s.path === this.picked) ?? pins[0] ?? list[0] ?? null;
  }
  pick(path, cx) { if (this.picked !== path) { this.picked = path; this.hitAt = 0; this.from = null; } cx?.notify?.(); }

  // ↑/↓: the conversation above or below (folded ones skipped), kept in view.
  move(by, cx) {
    const rows = this.rows(), cur = this.current();
    const at = rows.findIndex((r) => r.kind === "row" && r.s.path === cur?.path);
    for (let i = at + by; i >= 0 && i < rows.length; i += by) {
      if (rows[i].kind !== "row") continue;
      this.pick(rows[i].s.path, cx);
      this.scroll.scroll_to_item(i, "center");
      return;
    }
  }
  // A click in the list (the list names the row by its key): pick a conversation, fold or unfold a day's runs, or more.
  clickRow(key, rows, cx) {
    const k = String(key ?? "");
    if (k.startsWith("r-")) this.pick(k.slice(2), cx);
    else if (k.startsWith("fold-")) { const day = k.slice(5); if (this.folds.has(day)) this.folds.delete(day); else this.folds.add(day); cx?.notify?.(); }
    else if (k.startsWith("more-")) this.older(cx);
  }
  // Enter: Go to its tab when it is open, else Resume.
  primary(cx) {
    const s = this.current();
    if (!s) return;
    const open = openTabOf(s, this.open);
    if (open) openTab(open.space, open.tab);
    else openIn(s, s.resume);
    cx?.notify?.();
  }
  fork(cx) { const s = this.current(); if (s?.fork) openIn(s, s.fork); cx?.notify?.(); }

  // Pins or unpins a conversation (written to pinsPath at once).
  async togglePin(s, cx) {
    const has = this.pins.some((p) => p.path === s.path);
    const next = has ? this.pins.filter((p) => p.path !== s.path) : [s, ...this.pins];
    const text = await writePins(next, this.pinsText);
    if (text == null) { notify({ title: "The pin could not be saved", level: "warn", timeout: 3000 }); return; }
    this.pins = next; this.pinsText = text;
    cx?.notify?.();
  }
  copy(s, cx) {
    cx?.write_to_clipboard?.(s.id); this.copied = s.id; this.copiedAt = Date.now();
    notify({ title: "Conversation ID copied", level: "info", timeout: 1500 });
    cx?.notify?.();
    // "Copied" turns back into "Copy ID".
    cx?.spawn?.(async (cx) => { await new Promise((r) => setTimeout(r, COPIED_MS + 50)); cx?.notify?.(); });
  }

  // The picked conversation's messages: around the search's words when one is shown, else the last ones.
  async read(cx, s, q = null) {
    if (!s || (this.preview?.path === s.path && this.preview?.q === q)) return;
    this.preview = { path: s.path, q, turns: null, info: null, error: null, earlier: false, later: false };
    const r = await sidecar.historyShow(s.path, q);
    if (this.preview?.path !== s.path || this.preview?.q !== q) return;
    const shown = r.lines.find((l) => l.type === "shown");
    this.preview = { path: s.path, q, error: r.error ? r.error.message ?? "The log could not be read." : null,
      turns: r.lines.filter((l) => l.type === "turn"), info: r.lines.find((l) => l.type === "info") ?? null,
      earlier: shown?.earlier === true, later: shown?.later === true };
    cx?.notify?.();
  }

  setScope(scope, cx) { if (scope === this.scope) return; this.scope = scope; cx?.spawn?.((cx) => this.tick(cx, true)); cx?.notify?.(); }
  setAgent(agent, cx) { if (agent === this.agent) return; this.agent = agent; cx?.spawn?.((cx) => this.tick(cx, true)); cx?.notify?.(); }
  older(cx) { this.limit = Math.min(MAX_LIMIT, this.limit + PAGE); cx?.spawn?.((cx) => this.tick(cx, true)); cx?.notify?.(); }

  list(t) {
    const cur = this.current(), rows = this.rows(), words = this.words();
    const here = thisFolder();
    const searching = Boolean(this.input.value().trim());
    const n = this.shown().length;
    const count = searching ? (this.found?.sessions && this.foundFor(this.input.value().trim()) ? `${n} found` : "")
      : this.more ? `Newest ${n}` : n === 1 ? "1 conversation" : `${n} conversations`;
    const seg = (id, label, on, tip, act) => div().id(id).tooltip(tip).h(24).px(10).flex().items_center().rounded(6).text_size(12).flex_none()
      .text_color(on ? t.foreground : t.muted).when(on, (el) => el.bg(t.selected))
      .when(!on, (el) => el.hover((s) => s.text_color(t.foreground)))
      .on_click((_e, cx) => act(cx)).child(label);
    // An agent's mark: a gray monogram chip, as a space has in the sidebar (gray first: colour is for state only).
    const badge = (agent) => div().size(22).flex_none().flex().items_center().justify_center().rounded(6).text_size(10.5).font_semibold()
      .bg(t.raised).border(1).border_color(t.border).text_color(t.muted).tooltip(NAMES[agent] ?? agent)
      .child(agent === "claude" ? "C" : agent === "codex" ? "X" : "?");
    const row = (s) => {
      const open = openTabOf(s, this.open), m = s.match ? snippetParts(s.match, words) : null;
      return h_flex().id(`hist-${s.agent}-${s.id}`).h(s.match ? MATCH_ROW_H : ROW_H).px(8).gap(10).items_start().pt(s.match ? 6 : 7).rounded(6).flex_none()
        .when(cur?.path === s.path, (el) => el.bg(t.selected))
        .when(cur?.path !== s.path, (el) => el.hover((x) => x.bg(t.hover)))
        .child(div().flex_none().child(badge(s.agent)))
        .child(v_flex().flex_1().min_w(0).gap(2)
          .child(h_flex().gap(8).items_center()
            .child(div().flex_1().min_w(0).truncate().text_size(13).text_color(t.foreground).child(titleOf(s)))
            .child(div().flex_none().text_size(11).text_color(t.dim ?? t.muted).child(timeOf(s.at))))
          .child(h_flex().gap(6).items_center()
            .when(Boolean(open), (el) => el.child(div().id(`hist-open-${s.agent}-${s.id}`).flex_none().h(16).px(5).flex().items_center().rounded(8)
              .bg(t.raised).border(1).border_color(t.border).text_size(10.5).font_semibold().text_color(t.muted).tooltip("Running in a tab now").child("Open")))
            .child(div().flex_1().min_w(0).truncate().text_size(11.5).text_color(t.muted).tooltip(s.cwd ?? "")
              .child([projectName(s.cwd) || "no folder", s.branch].filter(Boolean).join(" · "))))
          .when(Boolean(m), (el) => el.child(h_flex().id(`hist-match-${s.agent}-${s.id}`).min_w(0).overflow_hidden().text_size(11.5).text_color(t.foreground)
            .child(div().flex_none().child(m.pre))
            .when(Boolean(m.hit), (x) => x.child(div().flex_none().px(1).rounded(3).bg(MARK).child(m.hit)))
            .child(div().flex_1().min_w(0).truncate().child(m.post)))));
    };
    const item = (r) => r.kind === "head"
      // Section labels as on Needs you: small capitals, the faintest text.
      ? div().id(`hist-day-${r.day}`).h(HEAD_H).px(8).pb(4).flex().items_end().flex_none().text_size(10.5).font_semibold().text_color(t.dim ?? t.muted).child(String(r.day).toUpperCase())
      : r.kind === "fold"
        // One gray row, as done and idle agents fold on Overview.
        ? h_flex().id(`hist-fold-${r.day}`).h(FOLD_H - 4).mt(2).px(8).gap(10).items_center().rounded(6).bg(t.raised).text_size(12.5).text_color(t.muted)
          .tooltip("Runs no one sat at: claude -p, the Agent SDK, codex exec. A search finds them too.")
          .hover((x) => x.text_color(t.foreground))
          .child(div().w(22).flex_none().flex().justify_center().child(svg(icon(r.open ? "chevron-down" : "chevron-right")).size(12)))
          .child(r.n === 1 ? "1 automated run" : `${r.n} automated runs`)
        : r.kind === "more"
          ? div().id("hist-older").h(MORE_H - 8).mt(4).flex().items_center().justify_center().rounded(6).text_size(12.5).text_color(t.accent)
            .hover((x) => x.bg(t.hover)).child(`Show ${PAGE} older`)
          : row(r.s);
    const searchBox = h_flex().h(30).px(10).gap(8).items_center().rounded(6).bg(t.raised).border(1).border_color(t.border)
      .child(svg(icon("search")).size(13).flex_none().text_color(t.muted))
      .child(div().flex_1().min_w(0).child(Input.new(this.input).w_full().text_size(13).text_color(t.foreground)))
      .when(searching, (el) => el.child(div().id("hist-clear").tooltip("Clear the search (Esc)").size(18).flex_none().flex().items_center().justify_center().rounded(4)
        .hover((x) => x.bg(t.hover)).on_click((_e, cx) => this.back(cx)).child(svg(icon("close")).size(11).text_color(t.muted))));
    const p = this.progress;
    return v_flex().id("hist-list").w(LIST_W).h_full().flex_none().border_r(1).border_color(t.border)
      .child(v_flex().px(12).pt(16).pb(6).gap(8).flex_none()
        .child(h_flex().items_center().gap(8)
          .child(div().id("hist-back").tooltip("Back to the chat (Esc, or ⌘⇧H again)").size(24).flex_none().flex().items_center().justify_center().rounded(6)
            .hover((x) => x.bg(t.hover)).on_click((_e, cx) => showScreen("chat")).child(svg(icon("chevron-left")).size(14).text_color(t.muted)))
          .child(div().flex_1().text_size(17).font_semibold().text_color(t.foreground).child("History"))
          .child(div().id("hist-count").text_size(12).text_color(t.dim ?? t.muted)
            .when(this.more && !searching && this.total != null, (el) => el.tooltip(`${this.total.toLocaleString("en-US")} logs on this computer. A search looks in all of them.`))
            .child(count)))
        .child(searchBox)
        .child(h_flex().gap(4)
          .child(seg("hist-scope-all", "All folders", this.scope === "all", "Every folder on this computer", (cx) => this.setScope("all", cx)))
          .child(seg("hist-scope-folder", here ? projectName(here) : "This folder", this.scope === "folder",
            here ? `Only ${shortFolder(here)}, the shown workspace's folder` : "The shown workspace has no folder", (cx) => this.setScope("folder", cx))))
        .child(h_flex().gap(4)
          .child(seg("hist-agent-all", "All agents", !this.agent, "Claude Code and Codex", (cx) => this.setAgent(null, cx)))
          .child(seg("hist-agent-claude", "Claude Code", this.agent === "claude", "Only Claude Code", (cx) => this.setAgent("claude", cx)))
          .child(seg("hist-agent-codex", "Codex", this.agent === "codex", "Only Codex", (cx) => this.setAgent("codex", cx))))
        // Under the filters, so they stay where they are while a search runs.
        .when(Boolean(this.searching), (el) => el.child(v_flex().id("hist-progress").gap(4)
          .child(div().h(3).w_full().rounded(2).bg(t.border).child(div().h_full().rounded(2).bg(t.accent).w(Math.round((LIST_W - 24) * (p ? p.done / Math.max(1, p.total) : 0.04)))))
          .child(h_flex().text_size(11.5).text_color(t.muted)
            .child(div().flex_1().child(p ? `Searched ${p.done.toLocaleString("en-US")} of ${p.total.toLocaleString("en-US")} logs…` : "Searching messages…"))
            .child(div().id("hist-stop").text_color(t.accent).hover((x) => x.underline()).on_click((_e, cx) => this.stopSearch(cx)).child("Stop"))))))
      .child(rows.length
        ? v_flex().id("hist-rows-box").relative().flex_1().min_h(0).px(8)
          .child(v_virtual_list("hist-rows", rows.length, rows.map(rowHeight), (i) => (rows[i].s ? `r-${rows[i].s.path}` : `${rows[i].kind}-${rows[i].day ?? ""}`), (range) => {
            const out = [];
            for (let i = range.start; i < range.end; i++) out.push(item(rows[i]));
            return out;
          }).track_scroll(this.scroll).on_item_click((key, cx) => this.clickRow(key, rows, cx)))
          .child(Scrollbar.vertical("hist-rows").absolute().inset_0())
        : div().id("hist-rows").flex_1().p(12).text_size(12.5).text_color(t.muted)
          .child(this.error ?? (this.searching ? "Searching messages…" : this.loaded ? (this.sessions.length || searching ? "Nothing matches." : this.scope === "folder" ? `No conversation ran in ${here ? shortFolder(here) : "this folder"}.` : "No Claude Code or Codex conversation was found on this computer.") : "Reading…")))
      // The keys as keycaps.
      .child(h_flex().id("hist-keys").h(30).px(14).gap(4).items_center().flex_none().border_t(1).border_color(t.border).text_size(11).text_color(t.muted)
        .children([[["↑", "↓"], "pick"], [["↩"], "resume"], [["⌘", "↩"], "fork"], [["esc"], "back"]].flatMap(([keys, what], i) => [
          ...keys.map((k) => div().h(18).min_w(18).px(4).flex().items_center().justify_center().flex_none().rounded(5)
            .bg(t.raised).border(1).border_color(t.border).text_size(10.5).child(k)),
          div().flex_none().pr(i < 3 ? 8 : 0).child(what)])));
  }

  detail(t, cx) {
    const s = this.current();
    if (!s) return div().id("hist-detail").flex_1();
    // A hit in the messages (not only in the title): the preview opens there.
    const words = s.match ? this.words() : [];
    // "Jump to end" reads the end again, without the words.
    const q = words.length && this.endOf !== s.path ? this.input.value().trim() : null;
    if (this.preview?.path !== s.path || this.preview?.q !== q) cx?.spawn?.((cx) => this.read(cx, s, q));
    const p = this.preview?.path === s.path && this.preview?.q === q ? this.preview : null;
    const open = openTabOf(s, this.open);
    const where = shortFolder(s.cwd) || "the same folder";
    const pinned = this.pins.some((x) => x.path === s.path);
    const info = p?.info;
    const button = (id, label, act, strong = false, tip = null) => div().id(id).when(Boolean(tip), (el) => el.tooltip(tip)).h(28).px(12).flex().items_center().rounded(6).text_size(12.5).flex_none()
      .text_color(strong ? t.background : t.foreground).bg(strong ? t.accent : t.chrome).border(1).border_color(strong ? t.accent : t.border)
      .hover((x) => x.opacity(0.85)).on_click((_e, cx) => act(cx)).child(label);
    const textWidth = Math.min(TEXT_W, Math.max(240, (this.width || 1100) - LIST_W - 48));
    const turns = p?.turns ?? [];
    // Every place a word is, [message, which one in it], in order: "n of m" counts these, ▲▼ step through them.
    const textOf = (m) => (m.role === "user" ? imagesOut(m.text).text : m.text ?? "");
    const hits = q ? turns.flatMap((m, i) => { if (!m.hit) return []; const ms = hitMarks(textOf(m), words); return ms.length ? ms.map((_, j) => [i, j]) : [[i, -1]]; }) : [];
    const hitAt = Math.min(this.hitAt, Math.max(0, hits.length - 1));
    const cur = hits.length ? hits[hitAt][0] : -1, curMark = hits.length ? hits[hitAt][1] : -1;
    // A message's marks; only the one shown is the current colour.
    const marksOf = (m, i) => (q ? hitMarks(textOf(m), words).map((x, j) => ({ ...x, current: i === cur && j === curMark })) : null);
    // With a hit: drawn from the message before it, so the hit is near the top; "Show earlier" draws them all.
    const from = this.from ?? (cur > 0 ? cur - 1 : 0);
    // Drawn as the chat draws them: what you typed in the gray bubble on the right, the agent's reply as plain
    // prose (Markdown); the words marked in the find colours.
    const mdKey = `hist-${String(s.id).slice(0, 8)}-`;
    // The match shown: a ring around it (around the bubble itself, not the row's width).
    const turn = (m, i) => div().id(`hist-turn-${i}`).w_full().max_w(TEXT_W).py(8)
      .when(i === cur && m.role !== "user", (el) => el.px(8).mx(-8).rounded(12).border(1).border_color(t.accent))
      .child(m.role === "user"
        ? h_flex().w_full().justify_end().child(v_flex().max_w(bubbleWidth(textWidth)).px(BUBBLE_PAD_X).py(BUBBLE_PAD_Y).gap(BUBBLE_GAP).rounded(16).bg(t.raised).text_color(t.foreground)
          .when(i === cur, (el) => el.border(1).border_color(t.accent))
          .when(Boolean(textOf(m)), (el) => el.child(markdownView(`${mdKey}u${i}`, textOf(m), t, bubbleTextWidth(textWidth), PREVIEW_K, null, marksOf(m, i))))
          .when(imagesOut(m.text).images > 0, (el) => el.child(div().text_size(IMAGES_FS).text_color(t.muted)
            .child(imagesOut(m.text).images === 1 ? "1 image" : `${imagesOut(m.text).images} images`))))
        : div().w_full().text_color(t.foreground).child(markdownView(`${mdKey}${i}`, m.text ?? "", t, textWidth, PREVIEW_K, null, marksOf(m, i))));
    const started = info?.started, span = started ? lengthOf(s.at - started) : null;
    const meta = [NAMES[s.agent] ?? s.agent, shortFolder(s.cwd) || "no folder", info?.branch ?? s.branch,
      started && dayOf(started) !== dayOf(s.at) ? `${dayOf(started)} ${timeOf(started)} – ${dayOf(s.at)} ${timeOf(s.at)}` : started ? `${dayOf(s.at)} ${timeOf(started)}–${timeOf(s.at)}` : `${dayOf(s.at)} ${timeOf(s.at)}`,
      span, info?.messages != null ? (info.messages === 1 ? "1 message" : `${info.messages} messages`) : null].filter(Boolean);
    // What was done, as the chat's own step chips.
    const chips = [info?.edited ? ["doc", info.edited === 1 ? "Edited 1 file" : `Edited ${info.edited} files`] : null,
      info?.commands ? ["terminal", info.commands === 1 ? "Ran 1 command" : `Ran ${info.commands} commands`] : null].filter(Boolean);
    const copied = this.copied === s.id && Date.now() - (this.copiedAt ?? 0) < COPIED_MS;
    const step = (by, cx) => { if (!hits.length) return; this.hitAt = (hitAt + by + hits.length) % hits.length; this.from = null; cx?.notify?.(); };
    return v_flex().id("hist-detail").flex_1().min_w(0).h_full()
      .child(v_flex().px(24).pt(16).pb(12).gap(6).flex_none().border_b(1).border_color(t.border)
        .child(div().id("hist-title").max_w(TEXT_W + 120).text_size(17).font_semibold().text_color(t.foreground).child(titleOf(s)))
        .child(div().id("hist-meta").truncate().text_size(12).text_color(t.muted).tooltip(s.cwd ?? "").child(meta.join(" · ")))
        .when(chips.length > 0, (el) => el.child(h_flex().id("hist-chips").gap(6).children(chips.map(([ic, c]) => h_flex().h(CHIP_H - 2).px(10).gap(6).items_center().rounded(14)
          .bg(t.chrome).border(1).border_color(t.border).text_size(12.5).text_color(t.muted).child(svg(icon(ic)).size(13).flex_none()).child(c)))))
        .child(h_flex().pt(4).gap(8).items_center()
          // Open in a tab now: go there. Resume would start a second agent writing the same conversation.
          .when(Boolean(open), (el) => el.child(button("hist-goto", `Go to tab “${open.name}”`, () => openTab(open.space, open.tab), true, "This conversation is open in that tab now (Enter)")))
          .when(Boolean(s.resume) && !open, (el) => el.child(button("hist-resume", "Resume in a new tab", () => openIn(s, s.resume), true, `Opens a new tab in ${where} and runs: ${(s.resume ?? []).join(" ")} (Enter)`)))
          .when(Boolean(s.fork), (el) => el.child(button("hist-fork", "Fork", () => openIn(s, s.fork), false, "A new conversation that starts from this one, in a new tab. This one stays as it is. (⌘Enter)")))
          .child(button("hist-copy", copied ? "Copied" : "Copy ID", (cx) => this.copy(s, cx), false, "Copies this conversation's id, to resume it yourself in a terminal with the agent's own command"))
          .child(button("hist-pin", pinned ? "Unpin" : "Pin", (cx) => cx?.spawn?.((cx) => this.togglePin(s, cx)), false, pinned ? "Take it off the top of the list" : "Keep it at the top of the list"))))
      .when(Boolean(q) && Boolean(p?.turns), (el) => el.child(h_flex().id("hist-hits").h(32).px(24).gap(10).items_center().flex_none().border_b(1).border_color(t.border).bg(t.raised).text_size(12).text_color(t.muted)
        .child(div().text_color(t.foreground).child(hits.length ? `${hitAt + 1} of ${hits.length} ${hits.length === 1 ? "match" : "matches"} for “${this.input.value().trim()}”` : `No message here has “${this.input.value().trim()}”`))
        .when(hits.length > 1, (x) => x
          .child(div().id("hist-hit-prev").tooltip("The match before").size(20).flex().items_center().justify_center().rounded(4).hover((y) => y.bg(t.hover)).on_click((_e, cx) => step(-1, cx)).child(svg(icon("chevron-up")).size(13).text_color(t.muted)))
          .child(div().id("hist-hit-next").tooltip("The match after").size(20).flex().items_center().justify_center().rounded(4).hover((y) => y.bg(t.hover)).on_click((_e, cx) => step(1, cx)).child(svg(icon("chevron-down")).size(13).text_color(t.muted))))
        .child(div().flex_1())
        .child(div().id("hist-end").text_color(t.accent).hover((x) => x.underline()).on_click((_e, cx) => { this.endOf = s.path; cx.notify?.(); }).child("Jump to end"))))
      .child(v_flex().id("hist-turns").flex_1().min_h(0).px(24).pt(16).pb(8).overflow_y_scrollbar()
        .when(Boolean(p?.earlier) || from > 0, (el) => el.child(v_flex().py(6).gap(4)
          .when(Boolean(info?.first) && info.first !== titleOf(s), (x) => x.child(div().id("hist-first").max_w(TEXT_W).truncate().text_size(12).text_color(t.muted).child(`Started with: “${info.first}”`)))
          .when(from > 0, (x) => x.child(div().id("hist-earlier").text_size(12).text_color(t.accent).hover((y) => y.underline()).on_click((_e, cx) => { this.from = 0; cx.notify?.(); })
            .child(from === 1 ? "Show 1 earlier message" : `Show ${from} earlier messages`)))
          .when(Boolean(p?.earlier) && from === 0, (x) => x.child(div().text_size(12).text_color(t.muted).child("Earlier messages are not shown here. Resume the conversation to see it all.")))))
        .children(turns.map((m, i) => (i >= from ? turn(m, i) : null)).filter(Boolean))
        .when(Boolean(p?.later), (el) => el.child(div().id("hist-later").py(6).text_size(12).text_color(t.accent).hover((x) => x.underline())
          .on_click((_e, cx) => { this.endOf = s.path; cx.notify?.(); }).child("Later messages: jump to the end")))
        .when(Boolean(p) && !p.turns?.length, (el) => el.child(div().py(12).text_size(12.5).text_color(t.muted).child(p.error ?? (p.turns ? "No messages in this conversation." : "Reading…")))));
  }

  render(cx) {
    const t = theme();
    const off = !historyOn();
    // Another pick, or another search: the preview starts at its hit again.
    if (this.endOf && this.endOf !== this.current()?.path) this.endOf = null;
    return watchEdge(h_flex().id("history-screen").size_full().bg(t.background).on_size_change((size) => { noteWindowHeight(size, BAR_H); if (size?.width > 0) this.width = Math.round(size.width); })
      .on_key_down((e, cx) => {
        const k = e?.key, m = e?.modifiers ?? {};
        if (k === "escape") { cx.stop_propagation?.(); this.back(cx); }
        else if (k === "down" || k === "arrowdown") { cx.stop_propagation?.(); this.move(1, cx); }
        else if (k === "up" || k === "arrowup") { cx.stop_propagation?.(); this.move(-1, cx); }
        else if (k === "enter" && (m.platform || m.cmd)) { cx.stop_propagation?.(); this.forkedAt = Date.now(); this.fork(cx); }
      }))
      .when(off, (el) => el.child(div().p(32).text_size(13).text_color(t.muted).child("History is off. To turn it on: Flockbook settings, History.")))
      .when(!off, (el) => el.child(this.list(t)).child(this.detail(t, cx)));
  }
}
