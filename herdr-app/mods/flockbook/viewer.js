// The picture viewer (C2): a click on a thumbnail opens the picture fitted to the app window, on a dark scrim. ← and →
// go to the other pictures of the same row (they stop at the first and the last, no wrap), Esc or a click beside the
// picture closes it. The helper makes the picture at the viewer's size (`picture --view`, docs/protocol.md); the
// file goes through the one path rule (pictures.js imageSource). Right-click "Open picture" still opens the original
// in the default app.
import { div, svg, image } from "gpui-kit";
import { h_flex } from "gpui-base";
import { theme, props, shared, setShared, openOverlay, closeOverlay, appHome, settings } from "herdr";
import { MOD } from "./modname.js";
import { icon } from "./state.js";
import { drawable, fitSize, imageSource } from "./pictures.js";
import * as sidecar from "./sidecar.js";

export const KEY_VIEWER = "flockbook.viewer";   // the open viewer's overlay id
// The viewer's file: the picture fitted in VIEW_SIDE × VIEW_SIDE (the helper's --view).
export const VIEW_SIDE = 2048;
// Room around the picture: for the arrows at the sides, the close button above and the counter below.
export const SIDE = 64, TOP = 56, BOTTOM = 56;
const BTN = 36;
// Herdr's zoom: on_size_change gives window px, the layout is in px as written (gpui-kit.d.ts ScrollPosition).
const appZoom = () => { const z = Number(settings?.()?.zoom); return z > 0 ? z : 1; };
// A size from on_size_change in layout px.
export const layoutSize = (sz, zoom = 1) => ({ w: Math.round((sz?.width ?? 0) / zoom), h: Math.round((sz?.height ?? 0) / zoom) });

// The next place from `i` of `n` going `d` (-1, +1): it stops at the ends.
export const step = (i, n, d) => Math.max(0, Math.min(n - 1, i + d));
// "2 / 5"; nothing for one picture.
export const counterText = (i, n) => (n > 1 ? `${i + 1} / ${n}` : null);
// What a key does in the viewer: "prev", "next", "close" or null.
export function keyAction(key) {
  const k = String(key ?? "").toLowerCase();
  return k === "left" || k === "arrowleft" ? "prev" : k === "right" || k === "arrowright" ? "next" : k === "escape" || k === "esc" ? "close" : null;
}

// Where the picture goes in a w × h window: its viewer size (VIEW_SIDE at most, never larger than it is) fitted in the
// room between the controls, centered. { x, y, w, h } in px, or null with no room or no size.
export function viewFit(pic, w, h) {
  const own = fitSize(pic, VIEW_SIDE, VIEW_SIDE);
  const room = { w: w - 2 * SIDE, h: h - TOP - BOTTOM };
  const s = own && fitSize({ width: own.w, height: own.h }, room.w, room.h);
  if (!s) return null;
  return { x: Math.round((w - s.w) / 2), y: Math.round(TOP + (room.h - s.h) / 2), w: s.w, h: s.h };
}

// The viewer's pictures and where it is; each picture's file as the helper made it. `ask(pic)` resolves the
// helper's `picture` line or null; `home()` the app's home.
export class ViewerState {
  constructor(pics, i, ask, home = () => appHome()) {
    this.pics = drawable(pics);
    this.i = step(Number(i) || 0, this.pics.length, 0);
    this.ask = ask; this.home = home;
    this.files = new Map();   // place → { state: "busy" | "ok" | "fail", src, why }
  }
  get n() { return this.pics.length; }
  get pic() { return this.pics[this.i] ?? null; }
  // Moves; true when it did (not at an end).
  go(d) { const j = step(this.i, this.n, d); if (j === this.i) return false; this.i = j; return true; }
  atStart() { return this.i <= 0; }
  atEnd() { return this.i >= this.n - 1; }
  // What the shown picture is: { src }, { failed: true, why }, or {} while it loads.
  shown() {
    const f = this.files.get(this.i);
    return f?.state === "ok" ? { src: f.src } : f?.state === "fail" ? { failed: true, why: f.why } : {};
  }
  // The next place to ask for: the shown one, then the ones beside it; null when they are all asked.
  wanted() {
    for (const j of [this.i, this.i + 1, this.i - 1]) if (j >= 0 && j < this.n && !this.files.has(j)) return j;
    return null;
  }
  // Asks for the shown picture, then the ones beside it (so ← and → show at once), one at a time: a quick run of
  // → does not start a helper call for each picture passed. `done()` after each.
  async load(done) {
    if (this.busy) return;
    this.busy = true;
    try {
      for (let j = this.wanted(); j != null; j = this.wanted()) await this.one(j, done);
    } finally { this.busy = false; }
  }
  async one(j, done) {
    const f = { state: "busy", src: null, why: null };
    this.files.set(j, f);
    let line = null;
    try { line = await this.ask(this.pics[j]); } catch { line = null; }
    const src = line?.ok === true ? imageSource(line.path, this.home?.()) : null;
    Object.assign(f, src ? { state: "ok", src } : { state: "fail", why: line?.why ?? null });
    done?.();
  }
}

// Opens the viewer on picture `i` of `pics` (a row's `pics`) of the log at `log`. One viewer: an open one closes.
export function openViewer(log, pics, i) {
  if (!log || !drawable(pics).length) return null;
  const old = shared(KEY_VIEWER);
  const id = openOverlay({ mod: MOD, props: { view: "viewer", log, pics: drawable(pics), i }, kind: "window", frame: "none",
    at: { x: 0, y: 0 }, width: 1, height: 1 });
  setShared(KEY_VIEWER, id);
  if (old && old !== id) closeOverlay(old);
  return id;
}

export class ViewerView {
  constructor(cx) {
    const p = props() ?? {};
    this.log = p.log ?? null;
    this.overlay = p.overlay ?? null;
    this.size = { w: 0, h: 0 };
    this.v = new ViewerState(p.pics, p.i, (pic) => sidecar.picture(this.log, pic, "view"));
    this.h = cx?.focus_handle?.() ?? null;
    this.load(cx);
    // A window does not take the keyboard when it opens: focus it after the first frame, so ← → Esc reach it.
    cx?.timer?.after?.(16, () => this.h?.focus?.());
  }

  load(cx) { cx?.spawn?.((cx) => this.v.load(() => cx?.notify?.())); }

  move(d, cx) { if (this.v.go(d)) { this.load(cx); cx?.notify?.(); } }

  closeSelf() {
    const id = this.overlay ?? shared(KEY_VIEWER);
    if (shared(KEY_VIEWER) === id) setShared(KEY_VIEWER, null);
    if (id) closeOverlay(id);
  }

  close(_cx) { if (this.overlay && shared(KEY_VIEWER) === this.overlay) setShared(KEY_VIEWER, null); }

  key(e, cx) {
    const a = keyAction(e?.key);
    if (!a) return false;
    if (a === "close") this.closeSelf(); else this.move(a === "next" ? 1 : -1, cx);
    return true;
  }

  render(cx) {
    const t = theme();
    const { w, h } = this.size;
    const keep = (_e, cx) => cx?.stop_propagation?.();   // a press here does not drag the window
    const pic = this.v.pic, fit = pic && w > 0 ? viewFit(pic, w, h) : null, s = this.v.shown();
    const pill = (id, child) => div().id(id).h(28).px(12).flex().items_center().rounded(14).bg(t.chrome).border(1).border_color(t.border)
      .text_size(12.5).text_color(t.foreground).child(child);
    const btn = (id, name, tip, off, action) => div().id(id).size(BTN).flex().items_center().justify_center().rounded(BTN / 2)
      .bg(t.chrome).border(1).border_color(t.border).text_color(off ? t.dim : t.foreground).tooltip(tip)
      .when(off, (el) => el.opacity(0.4))
      .when(!off, (el) => el.hover((x) => x.bg(t.hover)).on_click((_e, cx) => { cx?.stop_propagation?.(); action(cx); }))
      .on_mouse_down("left", keep).child(svg(icon(name)).size(16));
    const kids = [div().absolute().inset_0().bg("#000000").opacity(0.82)];
    if (fit) {
      const box = div().id("viewer-pic").absolute().left(fit.x).top(fit.y).w(fit.w).h(fit.h).rounded(6).overflow_hidden()
        .on_mouse_down("left", keep).on_click((_e, cx) => cx?.stop_propagation?.());
      kids.push(s.src ? box.child(image(s.src).w(fit.w).h(fit.h))
        : box.bg(t.chrome).border(1).border_color(t.border).flex().items_center().justify_center().text_size(13).text_color(t.muted)
          .child(s.failed ? div().px(12).text_center().child(s.why ? `Picture not available. ${s.why}` : "Picture not available") : "Loading…"));
    }
    if (this.v.n > 1 && w > 0) {
      const mid = Math.round(h / 2 - BTN / 2);
      kids.push(div().absolute().left(Math.round((SIDE - BTN) / 2)).top(mid).child(btn("viewer-prev", "chevron-left", "Previous (←)", this.v.atStart(), (cx) => this.move(-1, cx))));
      kids.push(div().absolute().left(w - SIDE + Math.round((SIDE - BTN) / 2)).top(mid).child(btn("viewer-next", "chevron-right", "Next (→)", this.v.atEnd(), (cx) => this.move(1, cx))));
      kids.push(h_flex().absolute().left(0).w(w).top(h - BOTTOM + 14).justify_center()
        .child(pill("viewer-count", counterText(this.v.i, this.v.n))));
    }
    if (w > 0) kids.push(div().absolute().left(w - SIDE + Math.round((SIDE - BTN) / 2)).top(Math.round((TOP - BTN) / 2))
      .child(btn("viewer-close", "close", "Close (Esc)", false, () => this.closeSelf())));
    const root = div().id("viewer").size_full().relative()
      .on_size_change((sz, cx) => { const n = layoutSize(sz, appZoom()); if (n.w !== this.size.w || n.h !== this.size.h) { this.size = n; cx?.notify?.(); } })
      .on_mouse_down("left", (_e, cx) => { cx?.stop_propagation?.(); this.h?.focus?.(); })
      // A click beside the picture (on the scrim) closes.
      .on_click((_e, cx) => { cx?.stop_propagation?.(); this.closeSelf(); })
      .on_key_down((e, cx) => { if (this.key(e, cx)) cx?.stop_propagation?.(); })
      .children(kids);
    if (this.h) root.track_focus(this.h);
    return root;
  }
}
