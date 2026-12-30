// The "chat" view: the shown agent's conversation, from the sidecar's `feed` (docs/protocol.md).
// The list is a virtual list with guessed heights (estimate.js): `list` measures rows itself, but it
// cannot be scrolled from code, and the chat must open at the newest message. Every row shows in full.
import { div, svg, image } from "gpui-kit";
import { v_flex, h_flex, TextView, Scrollbar, v_virtual_list, VirtualListScrollHandle } from "gpui-base";
import { theme, run, shared, setShared, settings, appHome, openOverlay, agents } from "herdr";
import { togglePalette, currentAgent, currentTerminal, openTerminal, bindAgent, boundAddress, agentName, machineOf, icon, SPIN_MS, FADE, shownScreen, viewOnScreen, windowUp, watchEdge, noteWindowHeight, KEY_WIN_H, KEY_STOP } from "./state.js";
import { Appear } from "./motion.js";
import { now, record, flush, loadTiming } from "./timing.js";
import * as sidecar from "./sidecar.js";
import { installCommand } from "./install.js";
import { emptyFeed, applyFeed, applyOlder, olderFrom, newerFrom, applyNewer, closeWindow, liveRows, keepFeed, keptFeed, dropFeed } from "./feedstate.js";
import { FindBar } from "./findbar.js";
import { notify } from "herdr";
import { rowHeight, textY, pictureBox } from "./estimate.js";
import { PictureLoader, showsPictures, stripLayout, stripHit, drawable } from "./pictures.js";
import { ROW_PAD_Y, BUBBLE_PAD_X, BUBBLE_PAD_Y, BUBBLE_GAP, IMAGES_FS, bubbleWidth, bubbleTextWidth, CHIP_H, CHIP_PAD_Y, CHIP_GAP, OPEN_INDENT,
  CALL_H, SEP_H, FOOTER_H, STATUS_H, CARD_ROW_H, OTHER_H, PIC_W, PIC_MAX } from "./metrics.js";
import { Composer } from "./composer.js";
import { markdownView, codeBlockAt, codeMarkdown } from "./mdblocks.js";
import { textScale, setting } from "./config.js";

// Herdr's zoom: line heights round in zoomed px (estimate.js lineHeight).
const appZoom = () => { const z = Number(settings?.()?.zoom); return z > 0 ? z : 1; };
import { openMenu, takeOpenPicture } from "./menu.js";
import { Cards, wanted } from "./cards.js";
import { startTop, BAR_H } from "./top.js";
import { button, danger, emptyScreen, fill, tile } from "./ui.js";
import { HelperUI, isRemoteProblem } from "./helpercard.js";
import { pollGlance, glanceOn, glanceFor, glancedAt, seenFor, markSeen, summaryFor } from "./glance.js";
import { outboxView } from "./outbox.js";
import { arrive, sinceLeft, sinceCard } from "./since.js";
import { KEY_JUMP, KEY_INPUT_H, term, readingLayout } from "./resources.js";
import { openViewer } from "./viewer.js";
// The key of a split row's second list item (ChatView.reveal): the row's id and this.
const PART2 = "~part2";
const LIST_END = "~end";  // the 1 px item after the last row (toNewest)

export const POLL_MS = 2000;
const POLL_SENT_MS = 800;   // while a message you sent is not in the log yet
const CHECK_MS = 400;
const READ_MAX_MS = 60000; // longer than any read can take (the helper gives another machine 35 s)
// Older rows load by themselves while all rows fit on screen (with FILL_PX to spare), at most AUTO_OLDER
// times a chat is opened: a log whose last 2 MB is only tool output can hold no rows for a long way back.
const AUTO_OLDER = 5, FILL_PX = 400;
const JUMP_WAIT_MS = 15000;   // Show in chat: a click this recent is for a chat made after it; the chat waits this long for its log
const FIND_KEY_MS = 80;   // how often the find keys (⌘F, ⌘G) are looked for
const JUMP_PAGES = 32;   // Show in chat reads back at most this many 2 MB pages (Resources reads 64 MB)

// A chat chip: a tool chip, a note from another agent, a running call. The caller adds what it shows.
function chip(t) {
  return h_flex().h(CHIP_H).px(11).gap(6).items_center().rounded(14).bg(fill(t, 2))
    .text_size(12.5).text_color(t.muted);
}
// Its arrow: down, and up while it is open.
const arrow = (t, open) => svg(icon(open ? "chevron-up" : "chevron-down")).size(11).flex_none().text_color(t.dim);
// The line at the left of what an open chip shows: it ties the calls (or the note) to their chip.
const opened = (t) => v_flex().relative().pl(OPEN_INDENT + 8).child(div().absolute().left(OPEN_INDENT).top(3).bottom(3).w(1).bg(t.border));

// The chip's SF Symbols name, mapped to one of this mod's icons.
export function chipIcon(symbol) {
  const s = String(symbol || "");
  if (s.startsWith("terminal")) return icon("terminal");
  if (s.startsWith("doc") || s.includes("pencil")) return icon("doc");
  if (s.includes("magnifyingglass")) return icon("search");
  return icon("tool");
}

// ⌘⌥↑ / ⌘⌥↓ (any order of the modifiers): the previous or next space.
export function spaceKey(e) {
  const m = e?.modifiers ?? {};
  if (!(m.platform || m.cmd) || !m.alt || m.shift || m.control) return null;
  return e.key === "up" ? "space.prev" : e.key === "down" ? "space.next" : null;
}

// A tool's input or a label in one line: its first line with text, and " …" when more lines follow.
// A one-line row draws every line of a multi-line text (a heredoc) over the rows around it.
export function oneLine(text) {
  const lines = String(text ?? "").split(/\r\n|\r|\n/).map((l) => l.replace(/\t/g, " ").trim());
  const i = lines.findIndex(Boolean);
  if (i < 0) return "";
  return lines.slice(i + 1).some(Boolean) ? `${lines[i]} …` : lines[i];
}

// Who sent a note (a user row with `from`, hc's "t2 docs-worker"): its name, else its terminal.
export function noteSender(from) {
  const [id, ...name] = String(from ?? "").trim().split(/\s+/);
  return name.join(" ") || id || "agent";
}

// The chat input's height, for the Resources window's bottom.
function noteInputHeight(size) {
  const h = Math.round(size?.height ?? 0);
  if (h > 0 && shared(KEY_INPUT_H) !== h) setShared(KEY_INPUT_H, h);
}

export class ChatView {
  // `alone`: the Flockbook Chat mod on its own, in a tab of its own (packages/flockbook-chat): { onScreen() } says
  // whether that tab is shown. No top bar then.
  constructor(cx, alone = null) {
    this.alone = alone;
    this.scroll = VirtualListScrollHandle.new();
    this.feeds = new Map();      // address → feed state (emptyFeed)
    this.address = null;         // the agent shown
    this.copied = null;          // "install" or "details": the problem screen's button that says Copied
    this.width = 0;              // the pane's width, from on_size_change
    this.follow = true;          // keep the newest row on screen
    this.endSeen = false;        // the last frame drew the last row (any part of it)
    this.lastAt = null;          // where the list was at the last look (watchScroll)
    this.open = new Set();       // tool rows that show their calls
    this.heights = new WeakMap(); // row → { w, open, k, zoom, h }
    this.split = null;            // { id, cut }: a row drawn as two list items, cut `cut` px from its top (reveal)
    this.lastPoll = 0;
    this.composer = new Composer(cx);
    this.composer.seen = (address) => { const f = this.feeds.get(address); return f ? { agent: f.agent ?? null, path: f.path ?? null } : null; };
    this.composer.rows = (address) => { const f = this.feeds.get(address); return f ? liveRows(f) : []; };
    this.composer.onSent = (address) => { if (address === this.address) this.lastPoll = 0; };
    this.stopSeen = shared(KEY_STOP)?.at;   // a ⌘. from before this copy is done
    this.top = {}; if (!alone) startTop(cx, this.top, "chat");
    // Thumbnails (pictures.js): asked of the helper from tick, at most 2 at a time.
    this.pictures = new PictureLoader((log, pic, box) => sidecar.picture(log, pic, box), () => appHome());
    this.press = null;   // the last left press in the list, for the click's hit test
    this.appear = new Appear();
    this.cards = new Cards(cx);
    this.helper = new HelperUI();
    this.refresh = (cx) => { this.lastPoll = 0; return this.poll(cx); };
    this.composer.onNewConversation = (_address, cx) => this.refresh(cx);
    this.composer.onSend = (address, cx) => { if (address === this.address) this.backToNewest(cx); };
    this.cards.canFocus = () => this.composer?.empty !== false;
    this.findBar = new FindBar(cx, this);
    this.switchTo(currentAgent()?.address ?? null);
    // A jump from before this copy started is done, unless it is recent: Show in chat from another screen makes the chat after the click.
    const j = shared(KEY_JUMP);
    this.jumped = j?.at && Date.now() - j.at < JUMP_WAIT_MS ? null : j?.at ?? null;
    if (this.placed() !== false && windowUp()) cx.spawn((cx) => this.poll(cx));
    cx.timer.every(CHECK_MS, (cx) => this.tick(cx));
    cx.timer.every(FIND_KEY_MS, (cx) => this.findBar.keys(cx));
    cx.spawn(async () => { if (await loadTiming()) cx.timer.every(1000, () => flush()); });
  }

  feed() { return this.address ? this.feeds.get(this.address) : null; }

  // Whether the chat is on screen: its block in the layout (state.js viewOnScreen, null when no layout holds it);
  // on its own, whether its tab is the one shown.
  placed() { return this.alone ? this.alone.onScreen() : viewOnScreen("chat"); }

  // Every chat opens at its newest message, also one read before.
  switchTo(address) {
    this.address = address; this.cards.shown = address;
    if (address && !this.feeds.has(address)) this.feeds.set(address, keptFeed(address) ?? emptyFeed(address));
    const f = address ? this.feeds.get(address) : null;
    if (f) closeWindow(f);
    this.findBar?.drop();
    this.split = null;
    this.follow = true; this.lastAt = null; this.open = new Set(); this.autoOlder = 0; this.pendingJump = null;
    this.arriving = Date.now(); this.away = null;
    this.toNewest();
  }

  // The chat is on screen with this agent's newest item: say so (glance.js). On the way in, first see how
  // long the chat was away: that is the "Since you left" card. `arriving`: when the chat came on screen (ms).
  // A glance line from before then can be old (nothing polls while the chat is not on screen), so the chat
  // waits for a newer one, and marks nothing until then.
  see(cx) {
    const a = this.address, g = a && glanceOn() ? glanceFor(a) : null;
    if (!g?.id) return;
    if (this.arriving) {
      if (glancedAt() < this.arriving) return;
      this.arriving = 0;
      this.away = arrive(a, seenFor(a), g, Date.now());
      if (this.away) cx.notify();
    }
    cx.spawn(() => markSeen(a));
  }

  // The owner's message the card names: bring it to the top of the list.
  jumpTo(id, cx) {
    const f = this.feed();
    if (f?.win && !f.rows.some((r) => r.id === id)) closeWindow(f);
    const i = f?.rows.findIndex((r) => r.id === id) ?? -1;
    if (i < 0) return;
    this.follow = false; this.toRow(i); cx.notify();
  }

  // The list's items: a row each, but the split row (reveal) as two, its first part `cut` px tall and the rest.
  // Their heights add up to the row's, so no other row moves when a row is split or joined again.
  items(rows) {
    const s = this.split, out = [];
    for (const row of rows) {
      const h = this.height(row);
      if (s && row.id === s.id && s.cut > 0 && s.cut < h) {
        out.push({ row, key: row.id, h: s.cut, top: 0 }, { row, key: row.id + PART2, h: h - s.cut, top: s.cut });
      } else out.push({ row, key: row.id, h, top: 0 });
    }
    return out;
  }
  // A row's index in f.rows → its (first) list item; and back.
  itemAt(i) {
    const s = this.split ? (this.feed()?.rows ?? []).findIndex((r) => r.id === this.split.id) : -1;
    return s >= 0 && i > s ? i + 1 : i;
  }
  rowAt(j) {
    const s = this.split ? (this.feed()?.rows ?? []).findIndex((r) => r.id === this.split.id) : -1;
    return s >= 0 && j > s ? j - 1 : j;
  }

  // A match on screen, in the middle (find bar). A row taller than the chat would show its middle, not the match:
  // the list goes to about half a screen above the match.
  // `at`: the match's start in the row's text.
  reveal(i, at) {
    const row = this.feed()?.rows[i];
    this.split = null;
    if (!row) return;
    const h = this.height(row);
    const view = this.viewHeight();
    if (h <= view || !Number.isInteger(at)) { this.scroll.scroll_to_item(this.itemAt(i), "center"); return; }
    const y = textY(row, this.colWidth(), at, textScale(), appZoom());
    this.toRow(i, Number.isFinite(y) ? Math.max(0, Math.min(h - 1, Math.round(y - view / 2))) : 0);
  }

  // The list at `y` px from its start, to the pixel. Herdr only brings an item into view: one below the screen comes
  // with its end at the bottom, so a long reply asked for "at the top" showed its last lines (measured on 0.1.21).
  // "center" is exact, so the row in the middle of the screen is split where one of its parts has its own middle there.
  toPlace(y) {
    const rows = this.feed()?.rows ?? [], mid = y + this.viewHeight() / 2;
    this.split = null;
    let top = 0;
    for (let i = 0; i < rows.length; i++) {
      const h = this.height(rows[i]), at = mid - top;
      if (at < h) {
        const second = at * 2 >= h, cut = second ? at * 2 - h : at * 2;
        if (cut > 0) this.split = { id: rows[i].id, cut };
        this.scroll.scroll_to_item(second && cut > 0 ? i + 1 : i, "center");
        return;
      }
      top += h;
    }
    this.toNewest();
  }
  // Row `i` at the top of the screen, or the place `down` px into it.
  toRow(i, down = 0) { this.toPlace(this.heightOf(i) + down); }
  // The first `n` rows' height.
  heightOf(n) { return (this.feed()?.rows ?? []).slice(0, n).reduce((sum, row) => sum + this.height(row), 0); }
  viewHeight() {
    const seen = this.scroll.viewport_size?.()?.height;
    return Number.isFinite(seen) && seen > 0 ? seen : (shared(KEY_WIN_H) ?? 800) - 120;
  }

  tick(cx) {
    const a = currentAgent()?.address ?? null;
    if (a !== this.address) { this.switchTo(a); this.lastPoll = 0; cx.notify(); }
    // Where the chat is: in a layout that holds it, its block says (state.js viewOnScreen); else the screen
    // this mod picked. Not on screen, or the window down: the helper is asked nothing.
    const placed = this.placed(), up = windowUp();
    const screen = placed === null ? shownScreen() : placed ? "chat" : "away";
    const awake = placed !== false && up;
    // Coming back to the chat screen (from Overview, Needs you, a shell tab) also opens at the end. Coming back
    // to it or to the window, the chat reads at once, and "Since you left" counts from when it was last seen.
    if (screen === "chat" && up && (this.screen !== "chat" || !this.up)) {
      if (this.screen !== "chat") { const f = this.feed(); if (f) closeWindow(f); this.follow = true; this.toNewest(); }
      this.arriving = Date.now();
      // Back from away (not the first look, which the constructor's read covers): read, status and card now,
      // and a jump waits for that read (wayIn, showJump).
      if (this.screen !== undefined) { this.wayIn = (this.wayIn ?? 0) + 1; this.lastPoll = 0; this.composer.statusAt = 0; this.cardsDue = true; }
      // From another screen the keyboard is nowhere: the card it waits with, else the reply box, so you can answer or type at once.
      if (this.screen !== undefined && this.screen !== "chat") this.takeKeys();
      if (this.pendingJump) this.pendingJump.since = this.arriving;   // its wait starts again with the chat on screen
      cx.notify();
    }
    this.screen = screen; this.up = up;
    if (this.helper.changed()) cx.notify();
    // ⌘. stops the agent it was pressed on, never one switched to since. Pressed with the chat off screen, it does nothing.
    const stop = shared(KEY_STOP);
    if (stop && stop.at !== this.stopSeen) {
      this.stopSeen = stop.at;
      if (awake && stop.address === this.address && Date.now() - stop.at < 2000) cx.spawn((cx) => this.composer.stop(cx, stop.address));
    }
    if (!awake) return;
    // "Show in chat" in the Resources window: once, for this agent, when its row is loaded (after the
    // way-in above, which opens at the newest). Taken only with the chat on screen.
    const j = shared(KEY_JUMP);
    if (j?.at && j.at !== this.jumped) { this.jumped = j.at; if (term(j.terminal) === term(this.address)) this.pendingJump = { row: j.row, pages: 0, path: null, since: Date.now() }; }
    this.showJump(cx);
    // "Open picture" in a chat menu (menu.js): opened here, where the work can finish.
    const op = takeOpenPicture(this.openedPic); if (op) this.openedPic = op;
    // On the way in, the glance is asked now, not after the usual wait.
    if (screen === "chat") { const force = Boolean(this.arriving) && this.forced !== this.arriving; if (force) this.forced = this.arriving; cx.spawn((cx) => pollGlance(cx, force)); this.see(cx); }
    cx.spawn((cx) => this.composer.pollStatus(cx));
    this.watchScroll(cx);
    const waiting = this.composer.outbox.of(this.address).length;
    // A bubble under the list came or went: the list's height with it.
    if (waiting !== this.waiting) { this.waiting = waiting; if (this.follow) this.toNewest(); }
    cx.spawn((cx) => this.composer.tick(cx));
    const agent = currentAgent();
    const due = this.cardsDue; this.cardsDue = false;
    cx.spawn((cx) => this.cards.poll(cx, this.address, wanted(agent, this.feed() ? liveRows(this.feed()) : null), due));
    if (this.wantOlder) { this.wantOlder = false; cx.spawn((cx) => this.loadOlder(cx)); }
    if (this.wantNewer) { this.wantNewer = false; cx.spawn((cx) => this.loadNewer(cx)); }
    cx.spawn((cx) => this.pictures.tick(() => cx.notify()));
    const soon = this.composer.outbox.of(this.address).some((m) => m.state === "sent");
    if (Date.now() - this.lastPoll >= (soon ? POLL_SENT_MS : POLL_MS)) return this.poll(cx);
  }

  takeKeys() {
    const c = this.cards.card(this.address);
    if (c && !c.answered && this.cards.focus && this.cards.canFocus()) this.cards.focus.focus();
    else this.composer.input.focus?.();
  }

  // Show in chat (Resources): the row when it is loaded. An older one: read back (--before, JUMP_PAGES at most) to
  // it, then show it. Waits for the chat's first read; another agent or log drops it. Not found: a hint, not nothing.
  showJump(cx) {
    const p = this.pendingJump, f = this.feed();
    // Only with the chat on screen (also when a page read back ends after it was hidden).
    if (!p || !f || this.placed() === false || !windowUp()) return;
    // Not read yet (or only an error so far, or no log): wait, JUMP_WAIT_MS at most.
    if (!f.loaded || f.path === null) {
      if (Date.now() - p.since < JUMP_WAIT_MS) return;
      this.pendingJump = null;
      notify({ title: "Could not show the message", body: "The chat could not read this agent's conversation.", level: "info", timeout: 4000 });
      return;
    }
    if (this.olderBusy) return;
    if (f.win) closeWindow(f);
    if (p.path !== null && p.path !== f.path) { this.pendingJump = null; return; }
    if (f.rows.some((r) => r.id === p.row)) { this.pendingJump = null; this.jumpTo(p.row, cx); return; }
    // Not in the rows yet: after the chat was away, wait for its first good read since (newer rows, maybe a
    // new log), then read back in that log.
    if (f.readFor !== this.wayIn && Date.now() - p.since < JUMP_WAIT_MS) return;
    if (p.path === null) p.path = f.path;
    const back = olderFrom(f);
    if (back !== null && p.pages < JUMP_PAGES && !p.failed) {
      p.pages++;
      cx.spawn(async (cx) => {
        const n = f.rows.length;
        await this.loadOlder(cx);
        if (f.rows.length === n && olderFrom(f) === back) p.failed = true;   // the read failed: nothing more came
        this.showJump(cx);
      });
      return;
    }
    this.pendingJump = null;
    notify(back === null
      ? { title: "Message not found", body: "Could not find this message in the chat's conversation.", level: "info", timeout: 4000 }
      : { title: "Message not loaded", body: "This message is older than what the chat has loaded. Scroll up to load older messages, then try again.", level: "info", timeout: 4000 });
  }

  // The first row is on screen and the log goes back further: read the 2 MB before and put it on
  // top, keeping the same row where it was.
  async loadOlder(cx) {
    const f = this.feed();
    const before = f ? olderFrom(f) : null;
    if (before === null || this.olderBusy) return;
    this.olderBusy = true; cx.notify();
    try {
      const t0 = now();
      const gen = f.gen;
      const answer = await sidecar.older(f.address, before, f.path, await this.picturesOn(f));
      record("feed.older", now() - t0);
      const added = applyOlder(f, answer, before, gen);
      // Following the end: rows added on top keep the end in view. Reading: the same text stays where it was.
      if (added && f === this.feed()) { this.watchScroll(cx); if (this.follow) this.toNewest(); else this.toRow(added, this.scroll.offset?.()?.y ?? 0); }
      // Only tool output in that range: go on back, within the same cap.
      const back = olderFrom(f);
      if (!added && f === this.feed() && back !== null && back < before && this.autoOlder < AUTO_OLDER) { this.autoOlder++; this.wantOlder = true; }
    } finally { this.olderBusy = false; cx.notify(); }
  }

  // The end of a jump window is on screen: read the rows after it and put them under (the same rows stay where
  // they are). The last part joins the tail: one list again. A read that moves nothing is not asked again.
  async loadNewer(cx) {
    const f = this.feed();
    const from = f ? newerFrom(f) : null;
    if (!from || this.newerBusy || f.win.stuck) return;
    this.newerBusy = true;
    try {
      const gen = f.gen;
      const answer = await sidecar.newer(f.address, from.after, from.until, f.path, await this.picturesOn(f));
      const added = applyNewer(f, answer, from.after, gen);
      // Only an answer that read and moved nothing: a failed read is asked again on the next scroll.
      if (!added && !answer.error && f.win && f.win.end === from.after) f.win.stuck = true;
    } finally { this.newerBusy = false; cx.notify(); }
  }

  // The row at the top of the list now (its id), or null.
  firstRow() { return this.feed()?.rows[this.rowAt(this.rangeStart ?? 0)]?.id ?? null; }

  // One `feed` for the shown agent. Notifies only when rows or the error changed.
  async poll(cx) {
    const f = this.feed();
    // One read at a time for each chat, so a slow machine holds up only its own chats. One that never ends is given up.
    if (!f || (f.busy && Date.now() - f.busy.at < READ_MAX_MS)) return;
    const read = f.busy = { at: Date.now() };
    this.lastPoll = Date.now();
    const way = this.wayIn;
    try {
      const t0 = now();
      const answer = await sidecar.feed(f.address, f.cursor, this.hasPicture !== undefined && !machineOf(f.address) ? this.hasPicture : await this.picturesOn(f));
      if (f.busy !== read) return;
      const t1 = now();
      const path = f.path;
      const at = applyFeed(f, answer);
      if (!answer.error && f.path && f.rows.length) keepFeed(f);
      else if (!f.rows.length) dropFeed(f.address);
      if (f.path !== path) this.pictures.forget(f.path);
      if (!answer.error) f.readFor = way;   // read since the chat last came on screen (tick)
      record("feed.exec", t1 - t0);
      record("feed.apply", now() - t1, at >= 0 ? 1 : 0);
      if (at >= 0 && f === this.feed()) {
        this.watchScroll(cx);
        if (this.follow) this.toNewest();
        cx.notify();
      }
    } finally { if (f.busy === read) f.busy = null; }
  }

  // ↓ or Back to newest: the end of the chat (a jump window closed).
  backToNewest(cx) {
    const f = this.feed();
    if (this.follow && !f?.win) return;
    if (f) closeWindow(f);
    this.follow = true; this.toNewest(); cx.notify();
  }

  // Pictures for this terminal: on this machine, with a helper that has `picture`. Else the count ("2 images").
  // The helper's answer is kept once it came, so a poll after the first reads the log at once.
  async picturesOn(f) {
    if (machineOf(f.address)) return false;
    if (this.hasPicture !== undefined) return this.hasPicture;   // asked once: polls after it call feed at once
    // An older helper (or one that did not answer) says false; that stays until the chat opens again.
    return (this.hasPicture = await sidecar.hasCommand("picture"));
  }

  // Follow the newest row or not, by where the list is. Back at the end: follow. Moved up with the same rows on it
  // (the scrollbar): stop. The last row on screen is not enough: in a reply taller than the chat it shows all the
  // way up, and the next new row pulled the reader down to its end.
  watchScroll(cx) {
    const y = this.scroll.offset?.()?.y, view = this.scroll.viewport_size?.()?.height, all = this.scroll.content_size?.()?.height;
    const known = [y, view, all].every(Number.isFinite) && view > 0, was = this.lastAt;
    this.lastAt = known ? { y, view, all } : null;
    if (this.feed()?.win) return;
    const end = known ? y + view >= all - 1 : this.endSeen;   // an older Herdr does not say where the list is
    const follow = this.follow ? end || !(was && known && was.view === view && was.all === all && y < was.y - 1) : this.endSeen && end;
    if (follow !== this.follow) { this.follow = follow; cx.notify(); }
  }

  toNewest() {
    // To the 1 px item after the last row (list). Asked for the last row itself, or for the bottom, Herdr brings a row
    // taller than the chat to its own top when it grew while its end was on screen, and to its end on the next call
    // (measured on 0.1.21): a long reply jumped up and down as it was written.
    const n = this.feed()?.rows.length ?? 0;
    if (n) this.scroll.scroll_to_item(this.itemAt(n), "top");
  }

  // The same with the Resources window open or closed (resources.js readingLayout).
  // on_size_change reports window pixels. Layout and hit testing use unzoomed units.
  column() { return readingLayout(this.width / appZoom()); }
  colWidth() { return this.column().width; }
  // The space left and right of the reading column (list rows, the find bar).
  columnPad() { return this.column().left; }

  height(row) {
    const w = this.colWidth(), open = this.open.has(row.id), k = textScale(), zoom = appZoom();
    const c = this.heights.get(row);
    if (c && c.w === w && c.open === open && c.k === k && c.zoom === zoom) return c.h;
    const h = rowHeight(row, w, open, k, zoom);
    this.heights.set(row, { w, open, k, zoom, h });
    return h;
  }

  // A row's content, without the list's fixed height. No handlers: list rows cannot have any.
  // `vid`: the views' id (the second part of a split row draws the row again, under another id).
  body(row, t, vid = row.id) {
    // Links only on the agent's replies (the helper sends them for no other row).
    const md = (text, w = this.colWidth()) => markdownView(vid, text || "", t, w, textScale(), row.k === "assistant" ? row.links : null, this.findBar.marks(row.id), appZoom());
    switch (row.k) {
      case "shell":
        return v_flex().w_full().py(ROW_PAD_Y)
          .child(v_flex().w_full().px(14).py(10).gap(4).rounded(12).bg(t.raised).border(1).border_color(t.border)
            .child(h_flex().h(20).items_center().gap(6).text_size(11.5).font_semibold().text_color(t.muted)
              .child(svg(icon("terminal")).size(14)).child("You · Shell"))
            .child(div().w_full().font_family("Menlo").text_size(13 * textScale()).text_color(t.foreground)
              .child(TextView.markdown("shell-" + vid, codeMarkdown(row.text || "")).selectable(true))));
      case "user":
        if (row.from != null) return this.agentNote(row, t, md);
        return h_flex().w_full().justify_end().py(ROW_PAD_Y)
          .child(v_flex().max_w(bubbleWidth(this.colWidth())).px(BUBBLE_PAD_X).py(BUBBLE_PAD_Y).gap(BUBBLE_GAP).rounded(18).bg(fill(t, 2)).text_color(t.foreground)
            .child(md(row.text, bubbleTextWidth(this.colWidth())))
            .when(showsPictures(row), (el) => el.child(h_flex().w_full().justify_end().child(this.strip(row, t, stripLayout(row.pics, bubbleTextWidth(this.colWidth()))))))
            .when(!showsPictures(row) && Boolean(row.images), (el) => el.child(div().text_size(IMAGES_FS).text_color(t.muted).child(row.images === 1 ? "1 image" : `${row.images} images`))));
      case "assistant":
        return div().w_full().py(ROW_PAD_Y).text_color(t.foreground).child(md(row.text));
      case "tools": return this.tools(row, t);
      case "sep":
        return h_flex().w_full().h(SEP_H).items_center().justify_center().text_size(11.5).text_color(t.dim).child(row.text || "");
      case "footer":
        return div().w_full().h(FOOTER_H).pt(2).text_size(11.5).text_color(t.dim).child(row.text || "");
      case "status":
        return h_flex().w_full().h(STATUS_H).items_center().justify_center().text_size(12).text_color(t.muted).child(row.text || "");
      case "perm": {
        // A call without a result yet. Whether it waits for an approval is the card's job (cards.js).
        const what = oneLine(row.text || row.perm?.title || row.perm?.tool) || "a tool";
        const pending = row.perm?.state === "pending";
        return h_flex().w_full().h(CARD_ROW_H).items_center().child(chip(t)
          .child(pending ? svg(icon("spinner")).size(11).text_color(t.working).spin(SPIN_MS) : svg(icon("check")).size(12).text_color(t.dim))
          .child(div().max_w(Math.floor(this.colWidth() * 0.8)).truncate().child(pending ? `Running · ${what}` : what)));
      }
      case "question":
        return this.note(t, row.question?.state === "pending" ? "The agent asks a question" : "Question answered");
      default:
        return div().h(OTHER_H);
    }
  }

  note(t, text) {
    return h_flex().w_full().h(CARD_ROW_H).items_center().child(chip(t).child(svg(icon("question")).size(13).flex_none()).child(div().truncate().child(oneLine(text))));
  }

  // A note from another agent: one line, "↳ name: first line", like a tool chip; open, the whole note under it.
  agentNote(row, t, md) {
    const open = this.open.has(row.id);
    const box = v_flex().w_full().py(CHIP_PAD_Y).gap(CHIP_GAP)
      .child(h_flex().child(chip(t)
        .child(div().max_w(this.colWidth() - 40).truncate().child(`↳ ${noteSender(row.from)}: ${oneLine(row.text)}`))
        .child(arrow(t, open))));
    if (!open) return box;
    return box.child(div().relative().pl(OPEN_INDENT).text_color(t.muted)
      .child(div().absolute().left(0).top(3).bottom(3).w(1).bg(t.border)).child(md(row.text, this.colWidth() - OPEN_INDENT)));
  }

  tools(row, t) {
    const open = this.open.has(row.id);
    const chips = row.chips || [];
    const running = chips.some((c) => (c.calls || []).some((k) => !k.done));
    const box = v_flex().w_full().py(CHIP_PAD_Y).gap(CHIP_GAP)
      .child(h_flex().gap(6).flex_wrap().children(chips.map((c) =>
        chip(t)
          .child(svg(chipIcon(c.symbol)).size(13).flex_none())
          .child(oneLine(c.text))
          .when(running, (el) => el.child(svg(icon("spinner")).size(11).text_color(t.working).spin(SPIN_MS)))
          .child(arrow(t, open)))));
    const pics = showsPictures(row) ? this.strip(row, t, stripLayout(row.pics, this.colWidth(), !open)) : null;
    if (!open) return pics ? box.child(pics) : box;
    const calls = chips.flatMap((c) => c.calls || []);
    // One line a call: a row is CALL_H tall (estimate.js counts it so), and clips whatever does not fit.
    return box.child(opened(t).gap(0).children(calls.map((k) => h_flex().h(CALL_H).overflow_hidden().gap(8).items_center().text_size(12)
      .child(div().flex_none().font_weight(500).text_color(t.foreground).child(oneLine(k.name) || "tool"))
      .child(div().flex_1().min_w(0).truncate().text_size(11.5).font_family("Menlo").text_color(t.muted).child(oneLine(k.summary)))
      .child(k.error ? div().flex_none().text_color(danger(t)).child("failed")
        : k.done ? svg(icon("check")).size(12).flex_none().text_color(t.dim)
        : svg(icon("spinner")).size(11).flex_none().text_color(t.working).spin(SPIN_MS)))))
      .when(Boolean(pics), (el) => el.child(pics));
  }

  // A row's pictures where stripLayout put them (the click's hit test reads the same layout). Each tile asks
  // for its thumbnail (twice its size in px, for a sharp picture on a Retina screen); until it is there a plain
  // tile, and "Picture not available" when the helper could not make it.
  strip(row, t, layout) {
    const log = this.feed()?.path ?? null, all = drawable(row.pics), z = appZoom();
    // One box for every tile of a size (2× for sharp pictures): a resize draws the same file, not a new one.
    const box = { w: Math.round(PIC_W * z * 2), h: Math.round(layout.maxH * z * 2) };
    const tiles = layout.tiles.map((tile) => {
      const s = log ? this.pictures.want(log, all[tile.i], box) : { failed: true };
      const el = div().absolute().left(tile.x).top(tile.y).w(tile.w).h(tile.h).rounded(8).overflow_hidden().bg(fill(t, 2));
      if (s.src) return el.child(image(s.src).w(tile.w).h(tile.h));
      el.border(1).border_color(t.border);
      return s.failed && tile.w >= 64 ? el.flex().items_center().justify_center().px(4).text_size(10.5).text_color(t.dim).child(div().truncate().child("Picture not available")) : el;
    });
    const m = layout.more;
    if (m) tiles.push(div().absolute().left(m.x).top(m.y).w(m.w).h(m.h).rounded(8).bg(fill(t, 2)).flex().items_center().justify_center()
      .text_size(12.5).text_color(t.muted).child(`+${m.n}`));
    return div().relative().flex_none().w(layout.w).h(layout.h).children(tiles);
  }

  // The picture at a press in a row's box (x, y in px against it, zoom taken off): { i } or { more: true }, or null.
  pictureAt(row, x, y) {
    const pad = this.columnPad();
    const b = pictureBox(row, this.colWidth(), this.open.has(row.id), textScale(), appZoom());
    return b ? stripHit(b.layout, x - pad - b.x, y - b.y) : null;
  }

  // Where the last left press was, against the row `i` of the list: from the list box's press, the scroll and the
  // rows' heights. Null when there was none.
  pressIn(i) {
    const p = this.press;
    if (!p || Date.now() - p.at > 2000) return null;
    const rows = this.feed()?.rows ?? [];
    let top = 0;
    for (let j = 0; j < i; j++) top += this.height(rows[j]);
    return { x: p.x, y: p.y + (this.scroll.offset?.()?.y ?? 0) - top };
  }

  // One list item: the guessed height and the reading column. A split row's second part: the row drawn whole,
  // moved up by the first part's height, and clipped.
  item(it, t) {
    const pad = this.columnPad();
    const box = div().h(it.h).w_full().pl(pad).pr(pad).overflow_hidden();
    if (!it.top) return box.child(this.body(it.row, t));
    return box.relative().child(div().absolute().top(-it.top).left(pad).right(pad).h(this.height(it.row)).child(this.body(it.row, t, it.key)));
  }

  // Right-click on a message (the user's, the agent's, a note from another agent): "Copy message", its markdown
  // as written; on a code box "Copy code" for that box first. Other rows: no menu. The list gives the press
  // against the row's box; the row's padding (and the first row's bar) is taken off to get the text's y.
  // Copy message works whatever the selection: a drag across two text views, or a redraw while the agent
  // writes, can leave ⌘C with nothing to copy.
  rowMenu(key, e) {
    const rows = this.feed()?.rows ?? [];
    const part2 = typeof key === "string" && key.endsWith(PART2);
    if (part2) key = key.slice(0, -PART2.length);
    const i = rows.findIndex((r) => r.id === key);
    const row = rows[i], y = e?.local_position?.y;
    const y0 = typeof y === "number" && part2 && this.split?.id === key ? y + this.split.cut : y;
    if (!row) return null;
    if (row.k === "shell") return openMenu([{ label: "Copy command", act: "copy", args: { text: row.text } }]);
    // On a picture: "Open picture" first (a tools row has no other item).
    const z = appZoom(), lp = e?.local_position;
    const cut = part2 && this.split?.id === key ? this.split.cut : 0;
    const hit = lp && showsPictures(row) ? this.pictureAt(row, lp.x / z, lp.y / z + cut) : null;
    const pic = hit?.i != null ? { label: "Open picture", act: "open-picture", args: { log: this.feed()?.path, pic: drawable(row.pics)[hit.i] } } : null;
    if (!(row.k === "assistant" || row.k === "user")) return pic ? openMenu([pic]) : null;
    const items = pic ? [pic] : [];
    const w = this.colWidth();
    const at = typeof y0 !== "number" ? null : row.k === "assistant" ? { y: y0 - ROW_PAD_Y, w }
      : row.from == null ? { y: y0 - ROW_PAD_Y - BUBBLE_PAD_Y, w: bubbleTextWidth(w) } : null;
    const code = at ? codeBlockAt(row.text || "", at.w, at.y, textScale(), appZoom()) : null;
    if (code !== null) items.push({ label: "Copy code", act: "copy", args: { text: code } });
    items.push({ label: "Copy message", act: "copy", args: { text: row.text || "" } });
    return openMenu(items);
  }

  click(key, cx) {
    if (typeof key === "string" && key.endsWith(PART2)) key = key.slice(0, -PART2.length);
    const row = this.feed()?.rows.find((r) => r.id === key);
    if (!row) return;
    // On a picture: the viewer on it (C2); on the "+N" tile: the viewer on the first one not shown. The rest of a
    // tools row opens or closes the row. Right-click "Open picture" opens the original in the default app (C1).
    const i = this.feed().rows.indexOf(row), at = showsPictures(row) ? this.pressIn(i) : null;
    const hit = at ? this.pictureAt(row, at.x, at.y) : null;
    this.press = null;
    if (hit?.i != null || hit?.more) { openViewer(this.feed()?.path, row.pics, hit.more ? PIC_MAX : hit.i); return; }
    if (row.k === "tools" || (row.k === "user" && row.from != null)) {
      if (this.open.has(row.id)) this.open.delete(row.id); else this.open.add(row.id);
      cx.notify();
    }
  }

  // A failed `feed` in words people can act on, with what to do: the install command (helper missing or another
  // version), Try again, Open terminal, and Copy details. The sidecar's own message below, whole (not cut off).
  problem(t, err) {
    if (isRemoteProblem(err)) return this.helper.problem(t, err, machineOf(this.address), this.refresh);
    // Helper on other machines: Never. One plain line: it is off, and where to turn it on.
    if (err.code === "remote-off") return this.center(t, "Not read on other machines", err.message || "Flockbook does not run its helper on other machines. To change it: Flockbook settings.");
    const say = {
      "not-agent": "This terminal runs no agent.",
      "no-terminal": "This agent's terminal is gone.",
      "no-core": "herdr-core is not running.",
      core: "herdr-core did not answer. Trying again.",
      locate: "This agent's conversation was not found yet.",
      read: "This agent's conversation could not be read.",
      "no-sidecar": "The Flockbook helper is missing. Install it with this command in a terminal:",
      protocol: "The Flockbook helper does not match this version. Install both again with this command in a terminal:",
    }[err.code] ?? "The conversation could not be loaded.";
    const install = err.code === "no-sidecar" || err.code === "protocol";
    const details = [err.code, err.message].filter(Boolean).join(": ");
    const copy = (what, text) => (cx) => { cx.write_to_clipboard?.(text); this.copied = what; cx.notify?.(); };
    const here = currentTerminal();
    const command = installCommand(Boolean(this.alone));
    const actions = [
      install && button(t, "problem-copy-install", this.copied === "install" ? "Copied" : "Copy install command", copy("install", command), { kind: "primary" }),
      !install && err.code !== "not-agent" && err.code !== "no-terminal" && button(t, "problem-retry", "Try again", (cx) => this.refresh(cx), { kind: "primary" }),
      ["locate", "read", "not-agent"].includes(err.code) && here && button(t, "problem-terminal", "Open terminal", () => openTerminal(here)),
      details && button(t, "problem-copy", this.copied === "details" ? "Copied" : "Copy details", copy("details", details)),
    ].filter(Boolean);
    return v_flex().id("problem").size_full().items_center().justify_center().gap(14).px(32)
      .child(tile(t, install ? "tool" : "message", { size: 44 }))
      .child(div().max_w(460).text_size(15).font_semibold().text_center().text_color(t.foreground).child(say))
      .when(install, (el) => el.child(div().id("problem-command").max_w(620).px(12).py(8).rounded(10).bg(t.raised)
        .border(1).border_color(t.border).text_size(11.5).font_family("Menlo").text_color(t.foreground).child(command)))
      .when(actions.length > 0, (el) => el.child(h_flex().gap(8).items_center().children(actions)))
      .when(Boolean(err.message), (el) => el.child(div().id("problem-details").max_w(520).text_size(12).text_center().text_color(t.muted).child(err.message)));
  }

  center(t, title, line = null, name = "message") { return emptyScreen(t, { name, title, line }); }

  // While the first read of a chat is under way: the shape of a conversation, in the reading column.
  loading(t) {
    const pad = this.columnPad(), w = this.colWidth();
    const bar = (part, h = 12) => div().w(Math.floor(w * part)).h(h).rounded(h > 20 ? 18 : 6).bg(fill(t, h > 20 ? 2 : 1));
    return v_flex().id("loading").size_full().pl(pad).pr(pad).pt(ROW_PAD_Y).gap(12)
      .child(h_flex().w_full().justify_end().child(bar(0.46, 42)))
      .child(div().h(4)).child(bar(0.86)).child(bar(0.92)).child(bar(0.58))
      .child(div().h(4)).child(bar(0.8)).child(bar(0.34));
  }

  // No agent in this workspace: the ways on from here.
  noAgent(t) {
    return div().id("no-agent").size_full().child(emptyScreen(t, { name: "message", title: "No agent to show", line: "No agent runs in this workspace.", actions: [
      button(t, "no-agent-new", "Start one", () => openOverlay({ mod: "new-menu", kind: "popup", width: 250, height: 512 }), { kind: "primary" }),
      setting("palette") === "on" && button(t, "no-agent-jump", "Go to another tab", () => togglePalette(), { key: "⌘K" }),
    ].filter(Boolean) }));
  }

  // What you sent and the log does not have yet, under the list in the reading column.
  onTheWay(t) {
    const items = this.composer.outbox.of(this.address);
    return items.length ? h_flex().w_full().pt(8).justify_center().child(div().w(this.colWidth()).child(outboxView(items, t, this.colWidth()))) : null;
  }

  // On its own with no agent: the agents to read, one row each; a click binds this tab to it. Its agent gone:
  // says so above the list.
  pickAgent(t) {
    const list = agents();
    const gone = boundAddress();
    const row = (a) => h_flex().id(`pick-${a.address}`).w_full().h(40).px(12).gap(10).items_center().rounded(8)
      .hover((s) => s.bg(t.hover)).on_click((_e, cx) => { bindAgent(a.address); this.switchTo(a.address); this.lastPoll = 0; cx.notify(); })
      .child(div().flex_1().min_w(0).truncate().text_size(13).text_color(t.foreground).child(agentName(a)))
      .child(div().flex_none().text_size(11.5).text_color(t.muted).child(a.space_name ?? ""));
    return v_flex().id("pick").size_full().items_center().justify_center().gap(8).px(24)
      .child(div().text_size(15).font_semibold().text_color(t.foreground).child(gone ? "This agent has stopped" : "Pick an agent to read"))
      .child(div().text_size(12.5).text_color(t.muted).child(list.length ? "Its conversation shows here as a chat, and you can reply from here." : "No agent is running. Start one in a terminal tab."))
      .child(v_flex().id("pick-list").w(360).gap(2).children(list.map(row)));
  }

  list(t, f) {
    const items = this.items(f.rows), n = items.length;
    const sizes = items.map((it) => it.h);
    const box = v_flex().relative().flex_1().min_h(0)
      // A press, for the click's hit test (on_item_click names the row only). No stop: text stays selectable.
      .on_mouse_down("left", (e) => { const p = e?.local_position, z = appZoom(); this.press = p ? { x: p.x / z, y: p.y / z, at: Date.now() } : null; })
      .on_scroll_wheel((e, cx) => {
        const up = e?.delta?.y > 0;
        if (this.follow && up) { this.follow = false; cx.notify(); }
        // Older rows load only when you scroll up while the first row is on screen.
        if (up && this.topSeen && olderFrom(f) !== null) this.wantOlder = true;
      })
      .child(v_virtual_list("chat", n ? n + 1 : 0, n ? [...sizes, 1] : sizes, (i) => items[i]?.key ?? LIST_END, (range) => {
        const t0 = now();
        // The end of a jump window: read on down. The end of the tail: follow it again (watchScroll).
        this.endSeen = range.end >= n;
        if (this.endSeen && f.win && !f.win.stuck && !this.newerBusy) this.wantNewer = true;
        this.topSeen = range.start === 0; this.rangeStart = range.start;
        // All rows fit on screen: a list that does not scroll gets no wheel to load older rows, so load them here.
        const fits = range.end >= n || sizes.reduce((a, b) => a + b, 0) < (shared(KEY_WIN_H) ?? 800) + FILL_PX;
        if (this.topSeen && fits && !this.wantOlder && !this.olderBusy && this.autoOlder < AUTO_OLDER && olderFrom(f) !== null) {
          this.autoOlder++; this.wantOlder = true;
        }
        const out = [];
        for (let i = range.start; i < range.end; i++) out.push(items[i] ? this.item(items[i], t) : div().h(1));
        record("chat.rows", now() - t0, range.end - range.start);
        return out;
      }).track_scroll(this.scroll).on_item_click((key, cx) => this.click(key, cx))
        .on_item_secondary_click((key, e) => this.rowMenu(key, e)))
      .child(Scrollbar.vertical("chat").absolute().inset_0());
    // A round ↓ that fades in while you read older messages and out when you are back at the end.
    if (n) {
      box.child(h_flex().absolute().bottom(12).left(0).right(0).justify_center()
        .child(div().id("jump").size(34).flex().items_center().justify_center().rounded(17)
          .bg(t.raised).border(1).border_color(t.border).shadow_sm().text_color(t.foreground)
          .opacity(this.follow ? 0 : 1).transition("opacity", FADE)
          .when(!this.follow, (el) => el.hover((s) => s.bg(t.hover)))
          .on_click((_e, cx) => this.backToNewest(cx))
          .child(svg(icon("arrow-down")).size(15))));
    }
    // A jump window (find bar): a bar on top says so, with the way back.
    if (f.win) box.child(h_flex().absolute().top(6).left(0).right(0).justify_center()
      .child(h_flex().id("window").h(28).px(12).gap(6).items_center().rounded(14).bg(t.raised).border(1).border_color(t.border).shadow_sm()
        .text_size(12).text_color(t.muted)
        .child("Showing an older part of the conversation ·")
        .child(div().id("window-back").text_color(t.accent).hover((s) => s.underline()).on_click((_e, cx) => this.backToNewest(cx)).child("Back to newest"))));
    // While older rows load: a small note under the bar's tabs. Drawn only then: a hidden spinner still costs frames.
    if (this.olderBusy) box.child(h_flex().absolute().top(f.win ? 40 : 6).left(0).right(0).justify_center()
      .child(h_flex().id("older").h(26).px(12).gap(6).items_center().rounded(13).bg(t.raised).border(1).border_color(t.border)
        .text_size(12).text_color(t.muted)
        .child(svg(icon("spinner")).size(11).spin(SPIN_MS)).child("Loading earlier messages")));
    return box;
  }

  render(cx) {
    const t0 = now();
    try { return this.draw(cx); } finally { record("chat.render", now() - t0); }
  }

  draw(cx) {
    const t = theme();
    const f = this.feed();
    let main;
    if (!f) main = this.alone ? this.pickAgent(t) : this.noAgent(t);
    else if (f.error && !f.rows.length) main = this.problem(t, f.error);
    else if (!f.loaded) main = this.loading(t);
    else if (!f.rows.length) main = f.path ? this.center(t, "No messages yet", "Write the first one below.")
      : this.center(t, "No conversation yet", "Flockbook has not found this agent's log. A new agent writes one after its first message.");
    else main = this.list(t, f);
    const stop = (_e, cx) => cx.stop_propagation();
    return watchEdge(v_flex().id("root").relative().size_full().min_w(0).bg(t.background))
      .on_size_change((size, cx) => { noteWindowHeight(size, BAR_H); if (Math.abs(size.width - this.width) >= 1) { this.width = size.width; cx.notify(); } })
      .on_drop((e, cx) => this.composer.addFiles(e?.paths, cx))
      // The chat input keeps ⌘⌥↑/↓ from the app's keys, so the chat switches spaces itself.
      .on_key_down((e, cx) => { const go = spaceKey(e); if (go) { cx.stop_propagation?.(); run(go); } })
      // Another agent's chat fades in; a new card fades in and rises into place.
      // No press stop on the content: an ancestor's stop_propagation on the left press makes TextView text
      // unselectable (Herdr 0.1.13 to 0.1.16 at least). No stop is needed: the block has no window_drag, only
      // the top bar above the screens moves the window.
      .when(this.findBar.on && !this.findBar.floating(), (el) => el.child(this.findBar.view(t, stop)))
      .child(v_flex().flex_1().min_h(0)
        .child(this.appear.wrap(main, "chat-body", this.address, cx).flex_1().min_h(0).flex().flex_col()))
      .when(Boolean(f) && Boolean(this.onTheWay(t)), (el) => el.child(this.onTheWay(t)))
      .when(Boolean(this.helper.removeCard(t, this.refresh)), (el) => el.child(h_flex().w_full().px(16).pt(8).justify_center()
        .on_mouse_down("left", stop).child(this.helper.removeCard(t, this.refresh))))
      .when(Boolean(f?.rows.length) && this.away?.address === this.address, (el) => el.child(h_flex().w_full().px(16).pt(8).justify_center()
        .on_mouse_down("left", stop).child(sinceCard(t, sinceLeft(liveRows(f), this.away, glanceFor(this.address)), summaryFor(this.address),
          (id, cx) => this.jumpTo(id, cx), (cx) => { this.away = null; cx.notify(); }))))
      .when(Boolean(f) && f.error?.code !== "not-agent" && !isRemoteProblem(f.error), (el) => {
        const card = this.cards.view(this.address, t, "chat-card");
        if (card) el.child(this.appear.wrap(h_flex().w_full().px(16).pt(8).justify_center().on_mouse_down("left", stop).child(card), "chat-card-in", `${this.address}:${this.cards.key?.(this.address) ?? ""}`, cx, 10));
        // Its height: the Resources window ends above it (resources.js placement).
        return el.child(div().id("composer-size").w_full().on_mouse_down("left", stop).on_size_change(noteInputHeight).child(this.composer.render(currentAgent(), t)));
      })
      // The find bar in the Resources column: last, so it draws over the list.
      .when(Boolean(this.findBar.floating()), (el) => el.child(this.findBar.view(t, stop)))
  }
}
