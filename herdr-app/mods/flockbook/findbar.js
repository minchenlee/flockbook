// The chat's find bar (⌘F, docs/protocol.md `search`): an input with "3 / 120", ↑ ↓ and ×, at the top of the
// Resources column (or the reading column's right edge when there is no room for that column).
// Enter (⌘G) and ↑ go to the next match, older (up the chat); ⇧Enter (⇧⌘G) and ↓ to the previous one, newer. Esc closes the bar and goes back
// to where the chat was. A match in a row not loaded opens a jump window there (feedstate.js openWindow). The state
// of one search is find.js; this file asks the helper and draws.
import { div, svg } from "gpui-kit";
import { h_flex, Input, InputState } from "gpui-base";
import { shared, setShared, notify } from "herdr";
import * as sidecar from "./sidecar.js";
import { newFind, searchFrom, applySearch, label, step, current, marksFor } from "./find.js";
import { openWindow, closeWindow, liveRows } from "./feedstate.js";
import { icon, shownScreen, KEY_FIND } from "./state.js";
import { findColumn, KEY_FIND_ON, FIND_PILL_H } from "./resources.js";
import { BAR_H } from "./top.js";
import { now, typingWait } from "./timing.js";

export const FIND_CONTEXT = "FlockbookFind";
export const FIND_CLOSE = "flockbook_find_close";
const TYPE_MS = 250;   // a search starts this long after the last key, at most (timing.js typingWait)
// Open or not, for the Resources window: it starts under the bar when both are in its column.
const setOn = (on) => { if (Boolean(shared(KEY_FIND_ON)) !== on) setShared(KEY_FIND_ON, on); };

// Esc in the box: bound under the bar's key context, so it closes only the bar.
let bound = false;
function bindClose(cx) {
  if (bound || typeof cx?.bind_keys !== "function") return;
  try { cx.bind_keys([{ keystroke: "escape", action: FIND_CLOSE, context: `${FIND_CONTEXT} > Input` }]); bound = true; }
  catch { /* no Esc: × closes the bar */ }
}

export class FindBar {
  // `chat`: the ChatView (its feed, scroll handle, follow and open notes).
  constructor(cx, chat) {
    this.chat = chat;
    this.on = false;         // the bar is shown
    this.s = null;           // the search (find.js newFind), or null
    this.gen = 0;
    this.dirty = false; this.typedAt = 0;
    this.took = null;        // how long the last search's first part took, in ms
    this.ready = null;       // the conversation made ready for a search: { address, done }
    this.origin = null;      // where the chat was when the bar opened: { follow, row }
    this.can = null;         // the helper has `search` (null: not asked yet)
    this.reading = null;     // the search whose jump window is being read
    this.seenKey = shared(KEY_FIND)?.at ?? null;
    this.input = InputState.new({ placeholder: "Find in chat" });
    bindClose(cx);
    // A new text stops the search under way: its answers and jumps are for the old text.
    this.input.on("change", (_e, cx) => { this.dirty = true; this.typedAt = Date.now(); this.s = null; cx.notify(); });
    this.input.on("submit", (e, cx) => this.go(e?.shift ? -1 : 1, cx));
  }

  // The keys (top.js sets KEY_FIND): asked often, so ⌘F opens the bar at once.
  keys(cx) {
    const k = shared(KEY_FIND);
    if (k?.at && k.at !== this.seenKey) { this.seenKey = k.at; this.command(k.c, cx); }
    if (this.on && this.dirty && Date.now() - this.typedAt >= typingWait(this.took, TYPE_MS)) { this.dirty = false; this.start(cx); }
  }

  // Only for the chat on screen: a hidden box must not take the keyboard from a terminal.
  command(c, cx) {
    if (shownScreen() !== "chat" || !this.chat.feed()) return;
    if (c === "find") return this.open(cx);
    if (!this.on) return this.open(cx);
    this.go(c === "find-prev" ? -1 : 1, cx);
  }

  open(cx) {
    if (!this.on) {
      this.on = true;
      setOn(true);
      this.origin = { follow: this.chat.follow, row: this.chat.firstRow() };
      if (this.input.value().trim()) { this.dirty = true; this.typedAt = 0; }
      if (this.can !== true) cx.spawn(async (cx) => { this.can = await sidecar.hasCommand("search"); cx.notify(); this.makeReady(); });
      else this.makeReady();
    }
    this.input.focus();
    try { this.input.set_selected_range({ start: 0, end: this.input.value().length }); } catch { /* the cursor stays */ }
    cx.notify();
  }

  // While the person types: the helper reads the conversation once, so the first search has little to wait for.
  makeReady() {
    const address = this.chat.feed()?.address;
    if (!address || !this.can || this.ready?.address === address) return;
    const r = { address };
    r.done = sidecar.searchReady(address).then((a) => { if (!a.error && this.ready === r) this.took = 0; }).catch(() => {});
    this.ready = r;
  }

  // Esc or ×: no bar, no marks, and the chat back where it was (the newest, or the row on top then).
  close(cx) {
    if (!this.on) return;
    const chat = this.chat, f = chat.feed(), o = this.origin;
    this.drop();
    chat.split = null;
    if (f) closeWindow(f);
    const i = o && !o.follow && f ? f.rows.findIndex((r) => r.id === o.row) : -1;
    if (i >= 0) { chat.follow = false; chat.scroll.scroll_to_item(chat.itemAt(i), "top"); }
    else { chat.follow = true; chat.toNewest(); }
    this.input.blur?.();
    cx.notify();
  }

  // Another agent: the bar goes, the chat does the rest (switchTo).
  drop() { if (this.on) setOn(false); this.on = false; this.s = null; this.origin = null; this.dirty = false; this.reading = null; }

  // The bar's place: at the top of the Resources column (resources.js findColumn), or null (the reading column's
  // right edge, in the flow).
  floating() { return this.on ? findColumn(this.chat.width) : null; }

  // A new search for the box's text, newest first, part after part.
  start(cx) {
    const chat = this.chat, f = chat.feed();
    if (!f || this.can === false) { this.s = null; return; }
    const s = newFind(this.input.value(), ++this.gen);
    s.address = f.address;
    this.s = s;
    cx.notify();
    if (searchFrom(s)) cx.spawn((cx) => this.run(cx, s));
  }

  async run(cx, s) {
    for (;;) {
      const from = searchFrom(s);
      if (!from || this.s !== s) return;
      if (this.ready?.address === s.address) await this.ready.done;   // it reads the same lines: twice is slower
      if (this.s !== s) return;
      const t0 = now();
      const answer = await sidecar.search(s.address, s.q, from.before, from.path);
      if (from.before === null) this.took = now() - t0;
      if (this.s !== s) return;
      const had = s.matches.length;
      applySearch(s, answer, from);
      if (!had && s.matches.length) this.show(cx);
      cx.notify();
    }
  }

  go(dir, cx) {
    if (this.dirty) { this.dirty = false; this.start(cx); return; }
    const s = this.s;
    if (!s) return;
    if (step(s, dir)) this.show(cx);
    cx.notify();
  }

  // The match shown: its row on screen (a collapsed note opened). Not loaded: read the part of the log that ends
  // with it and show that (a jump window), with a bar to go back to the newest.
  show(cx) {
    const s = this.s, m = s && current(s), chat = this.chat, f = chat.feed();
    if (!m || !f || f.address !== s.address) return;
    const seek = () => {
      const i = f.rows.findIndex((r) => r.id === m.row);
      if (i < 0) return false;
      const r = f.rows[i];
      if (r.k === "user" && r.from != null) chat.open.add(r.id);
      chat.follow = false; chat.reveal(i, m.start);
      return true;
    };
    if (seek()) return;
    if (f.win && liveRows(f).some((r) => r.id === m.row)) { closeWindow(f); if (seek()) return; }
    if (this.reading === s || f.path === null || f.path !== s.path || !Number.isInteger(m.hit?.upto)) return;
    this.reading = s;
    cx.spawn(async (cx) => {
      let ok = false;
      try {
        const gen = f.gen;
        const answer = await sidecar.older(f.address, m.hit.upto, f.path);
        if (this.s !== s || chat.feed() !== f) return;
        ok = openWindow(f, answer, m.hit.upto, gen) && current(s) === m && seek();
      } finally { if (this.reading === s) this.reading = null; cx.notify(); }
      if (this.s !== s) return;
      if (current(s) !== m) this.show(cx);
      else if (!ok) notify({ title: "Could not show the match", body: "This part of the conversation could not be read.", level: "info", timeout: 4000 });
    });
  }

  // The marks for one row's text (mdblocks.js markdownView), or null.
  marks(rowId) { return this.on && this.s ? marksFor(this.s, rowId) : null; }

  view(t, stop) {
    if (!this.on) return null;
    const s = this.s, l = s ? label(s) : { count: "", searching: "" };
    const count = this.can === false ? "Update the Flockbook helper to search" : l.count;
    // A floating pill (DESIGN.md: pills are height / 2 round; e2 = hairline + shadow), as the chat's other
    // overlays ("Back to newest", "Loading older"), at the reading column's right edge.
    const button = (id, child, act) => div().id(id).size(24).flex_none().flex().items_center().justify_center().rounded(12)
      .text_size(13).text_color(t.muted).hover((st) => st.bg(t.hover).text_color(t.foreground))
      .on_click((_e, cx) => act(cx)).child(child);
    const col = this.floating(), pad = this.chat.columnPad();
    const wrap = col
      // In the Resources column, on top (resources.js findColumn); chat.js draws it last, over the list.
      ? div().id("find").absolute().top(col.y - BAR_H).right(col.right).w(col.width)
      : h_flex().id("find").w_full().pl(pad).pr(pad).pt(8).justify_end();
    return wrap.on_mouse_down("left", stop)
      .child(h_flex().id("find-bar").when(Boolean(col), (el) => el.w_full()).when(!col, (el) => el.w(340).max_w_full()).h(FIND_PILL_H).pl(12).pr(4).gap(4).items_center().rounded(16)
        .bg(t.raised).border(1).border_color(t.border).shadow_sm().text_size(13)
        .key_context(FIND_CONTEXT).on_action(FIND_CLOSE, (_e, cx) => this.close(cx))
        .child(svg(icon("search")).size(13).flex_none().text_color(t.muted))
        .child(div().flex_1().min_w(0).child(Input.new(this.input).w_full().h_full().text_size(13).text_color(t.foreground)))
        .when(Boolean(l.searching), (el) => el.child(div().flex_none().text_size(11.5).text_color(t.dim).child(l.searching)))
        .when(Boolean(count), (el) => el.child(div().id("find-count").flex_none().text_size(12).text_color(t.muted).child(count)))
        // The newest is at the bottom: ↑ goes up the chat (older, as Enter), ↓ down (newer, as ⇧Enter).
        .child(button("find-prev", svg(icon("chevron-up")).size(14), (cx) => this.go(1, cx)))
        .child(button("find-next", svg(icon("chevron-down")).size(14), (cx) => this.go(-1, cx)))
        .child(button("find-close", svg(icon("close")).size(12), (cx) => this.close(cx))));
  }
}
