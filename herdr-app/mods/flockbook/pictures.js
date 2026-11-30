// The chat's pictures: where each one goes in its row, which file `image()` draws, and the queue that asks the
// helper for thumbnails (docs/protocol.md, picture). The layout is pure: the drawing (chat.js), the height guess
// (estimate.js) and the click's hit test all read it, so a picture is where the click looks for it.
import { PIC_H, PIC_W, PIC_FOLDED_H, PIC_GAP, PIC_MAX, MORE_W, MORE_MIN_H } from "./metrics.js";

// The pictures a row can draw: a size the helper read from the picture.
export const drawable = (pics) => (Array.isArray(pics) ? pics : []).filter((p) => p && p.width > 0 && p.height > 0);
// The row shows its pictures (else a user row shows "N images", a tools row nothing).
export const showsPictures = (row) => drawable(row?.pics).length > 0;

// A picture scaled down to fit maxW × maxH, in whole px, never larger than it is, at least 1.
export function fitSize(p, maxW, maxH) {
  const w = Number(p?.width), h = Number(p?.height);
  if (!(w > 0 && h > 0) || !(maxW > 0 && maxH > 0)) return null;
  const k = Math.min(1, maxW / w, maxH / h);
  return { w: Math.max(1, Math.round(w * k)), h: Math.max(1, Math.round(h * k)) };
}

// The strip for `pics` in a box `width` wide. `folded`: a tool group's while its calls are hidden (smaller).
// Left to right, a new line when the next one does not fit; each line as high as its highest. Gives the strip's
// size and each tile against its top left: { w, h, tiles: [{ i, x, y, w, h }], more: { n, x, y, w, h } | null }.
export function stripLayout(pics, width, folded = false) {
  const all = drawable(pics), shown = all.slice(0, PIC_MAX), n = all.length - shown.length;
  const maxH = folded ? PIC_FOLDED_H : PIC_H, maxW = Math.max(1, Math.min(PIC_W, Math.floor(width)));
  const boxes = shown.map((p) => fitSize(p, maxW, maxH));
  const tallest = Math.max(0, ...boxes.map((b) => b.h));
  if (n > 0) boxes.push({ w: Math.min(MORE_W, maxW), h: Math.max(MORE_MIN_H, tallest), more: n });
  const tiles = [];
  let more = null, x = 0, y = 0, lineH = 0, w = 0;
  for (const [i, b] of boxes.entries()) {
    if (x > 0 && x + b.w > width) { y += lineH + PIC_GAP; x = 0; lineH = 0; }
    const t = { x, y, w: b.w, h: b.h };
    if (b.more) more = { n: b.more, ...t }; else tiles.push({ i, ...t });
    x += b.w + PIC_GAP; lineH = Math.max(lineH, b.h); w = Math.max(w, x - PIC_GAP);
  }
  return { w, h: boxes.length ? y + lineH : 0, tiles, more, maxH };
}

// What is at (x, y) in a strip: { i } a picture (its place in `drawable(pics)`), { more: true } the "+N" tile, or null.
export function stripHit(layout, x, y) {
  const inside = (t) => x >= t.x && x < t.x + t.w && y >= t.y && y < t.y + t.h;
  const t = layout.tiles.find(inside);
  if (t) return { i: t.i };
  return layout.more && inside(layout.more) ? { more: true } : null;
}

// The one path rule: the helper's file → what `image()` is given. image() draws files under the app's home only,
// by a path relative to it. Null when the file is not under it (then the tile says the picture is not available).
export function imageSource(path, home) {
  const p = String(path ?? ""), h = String(home ?? "").replace(/\/+$/, "");
  if (!h || !p.startsWith(h + "/")) return null;
  const rel = p.slice(h.length + 1);
  return rel.split("/").some((s) => s === ".." || s === "") ? null : rel;
}

// Thumbnails asked of the helper. The drawing names what it needs (`want`, no handlers or notify in a list row);
// `tick` starts at most BUSY at a time, the newest wanted first, and notifies when one is done. A picture that
// failed is not asked again for this log. One a frame did not want for STALE_MS is dropped from the queue.
export const BUSY = 2, STALE_MS = 2000, MAX_KEPT = 600;
export const pictureKey = (log, pic, box) => `${log}|${pic.digest}|${pic.offset ?? pic.file}#${pic.index ?? 0}|${box.w}x${box.h}`;

export class PictureLoader {
  // `ask(log, pic, box)`: resolves the helper's `picture` line or null. `clock`: ms (tests pass their own).
  // `home()`: the app's home (imageSource).
  constructor(ask, home = () => null, clock = () => Date.now()) {
    this.ask = ask; this.home = home; this.clock = clock;
    this.state = new Map();   // key → { state: "wait" | "busy" | "ok" | "fail", src, at, log, pic, box }
    this.busy = 0;
  }

  // The thumbnail for one tile: { src } when it is ready, { failed: true }, or {} while it loads.
  want(log, pic, box) {
    const key = pictureKey(log, pic, box);
    let s = this.state.get(key);
    if (!s) {
      if (this.state.size >= MAX_KEPT) for (const [k, x] of this.state) if (x.state !== "busy") this.state.delete(k);
      s = { state: "wait", src: null, log, pic, box };
      this.state.set(key, s);
    }
    s.at = this.clock();
    return s.state === "ok" ? { src: s.src } : s.state === "fail" ? { failed: true } : {};
  }

  // Thumbnails of other logs, and waiting ones, go; a ready or failed one of this log stays.
  forget(log = null) {
    for (const [k, s] of this.state) if (s.state === "wait" || (log !== null && s.log !== log)) this.state.delete(k);
  }

  // Starts what may start. `done()`: one finished (the view notifies).
  tick(done) {
    const now = this.clock();
    const waiting = [...this.state.entries()].filter(([, s]) => s.state === "wait");
    for (const [k, s] of waiting) if (now - s.at > STALE_MS) this.state.delete(k);
    const next = waiting.filter(([, s]) => now - s.at <= STALE_MS).sort((a, b) => b[1].at - a[1].at);
    const started = [];
    while (this.busy < BUSY && next.length) {
      const [, s] = next.shift();
      s.state = "busy"; this.busy++;
      started.push((async () => {
        let line = null;
        try { line = await this.ask(s.log, s.pic, s.box); } catch { line = null; }
        const src = line?.ok === true ? imageSource(line.path, this.home?.()) : null;
        s.state = src ? "ok" : "fail"; s.src = src; this.busy--;
        done?.();
        this.tick(done);   // the next ones at once, not on the view's next tick
      })());
    }
    return Promise.all(started);
  }
}
