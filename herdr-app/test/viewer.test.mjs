import { test, beforeEach } from "node:test";
import assert from "node:assert/strict";
import { fake, log, reset } from "./stub/herdr.mjs";
import { textOf, byId } from "./stub/ui.mjs";
import { fakeCx } from "./fake-cx.mjs";
import { forgetCommands } from "../mods/flockbook/sidecar.js";
import { step, counterText, keyAction, viewFit, layoutSize, ViewerState, ViewerView, openViewer, KEY_VIEWER, SIDE, TOP, BOTTOM } from "../mods/flockbook/viewer.js";

beforeEach(() => { reset(); forgetCommands(); });

const jl = (...lines) => ({ code: 0, stdout: lines.map((l) => JSON.stringify(l)).join("\n") + "\n", stderr: "" });
const header = { type: "header", protocol: 1, sidecar: "0.1.0", command: "picture" };
const end = { type: "end", ok: true };
const pic = (d, w = 400, h = 200) => ({ digest: d, offset: 1, index: 0, width: w, height: h, mime: "image/png" });
const PICS = [pic("a"), pic("b"), pic("c")];

test("step stops at the ends (no wrap); the counter shows for two or more", () => {
  assert.equal(step(0, 3, -1), 0);
  assert.equal(step(0, 3, 1), 1);
  assert.equal(step(2, 3, 1), 2);
  assert.equal(step(5, 3, 0), 2, "a place past the end is the last");
  assert.equal(counterText(1, 5), "2 / 5");
  assert.equal(counterText(0, 1), null);
});

test("keys: ← → step, Esc closes, others do nothing", () => {
  assert.equal(keyAction("left"), "prev");
  assert.equal(keyAction("ArrowRight"), "next");
  assert.equal(keyAction("escape"), "close");
  assert.equal(keyAction("a"), null);
  assert.equal(keyAction(undefined), null);
});

test("viewFit: fits between the controls, centered, never larger than the picture", () => {
  // A small picture in a large window stays its size, centered in the room.
  const s = viewFit(pic("s", 300, 200), 1200, 800);
  assert.deepEqual([s.w, s.h], [300, 200]);
  assert.equal(s.x, (1200 - 300) / 2);
  assert.equal(s.y, TOP + (800 - TOP - BOTTOM - 200) / 2);
  // A large wide picture is cut down to the room's width; the side keeps its ratio.
  const w = viewFit(pic("w", 8000, 2000), 1200, 800);
  assert.equal(w.w, 1200 - 2 * SIDE);
  assert.ok(Math.abs(w.w / w.h - 4) < 0.02);
  assert.ok(w.x >= SIDE && w.y >= TOP && w.y + w.h <= 800 - BOTTOM);
  // A tall one is cut to the room's height.
  const t = viewFit(pic("t", 1000, 4000), 1200, 800);
  assert.equal(t.h, 800 - TOP - BOTTOM);
  // No room, no size.
  assert.equal(viewFit(pic("x"), 100, 100), null);
  assert.equal(viewFit({ digest: "n" }, 1200, 800), null);
});

test("ViewerState: open, next, prev, the ends; loads the shown one first, then its neighbours", async () => {
  const asked = [];
  const v = new ViewerState(PICS, 1, async (p) => { asked.push(p.digest); return p.digest === "c" ? { ok: false, why: "gone" } : { ok: true, path: `/h/app/flockbook/pictures/v-${p.digest}.png` }; }, () => "/h/app");
  assert.deepEqual([v.i, v.n, v.atStart(), v.atEnd()], [1, 3, false, false]);
  assert.deepEqual(v.shown(), {}, "loading");
  let done = 0; await v.load(() => done++);
  assert.deepEqual(asked, ["b", "c", "a"]);
  assert.equal(done, 3);
  assert.deepEqual(v.shown(), { src: "flockbook/pictures/v-b.png" });
  assert.equal(v.go(1), true);
  assert.deepEqual(v.shown(), { failed: true, why: "gone" });
  assert.equal(v.go(1), false, "stops at the last");
  assert.equal(v.atEnd(), true);
  v.go(-1); v.go(-1);
  assert.equal(v.go(-1), false, "stops at the first");
  await v.load(); assert.equal(asked.length, 3, "each picture is asked once");
});

test("layoutSize: window px over the zoom", () => {
  assert.deepEqual(layoutSize({ width: 1500, height: 1000 }, 1.25), { w: 1200, h: 800 });
  assert.deepEqual(layoutSize({ width: 1200, height: 800 }), { w: 1200, h: 800 });
});

test("ViewerState: one helper call at a time, however fast it moves; it follows where it is", async () => {
  const many = ["a", "b", "c", "d", "e", "f", "g", "h"].map((d) => pic(d));
  const waits = [], asked = [];
  const v = new ViewerState(many, 0, (p) => { asked.push(p.digest); return new Promise((r) => waits.push(() => r({ ok: true, path: `/h/app/v-${p.digest}.png` }))); }, () => "/h/app");
  const run = v.load();
  for (let k = 0; k < 7; k++) { v.go(1); v.load(); }
  assert.equal(waits.length, 1, "one call in flight");
  while (waits.length) { waits.shift()(); await new Promise((r) => setTimeout(r, 0)); }
  await run;
  assert.deepEqual(asked, ["a", "h", "g"], "after the first: the shown one, then its neighbour");
  assert.deepEqual(v.shown(), { src: "v-h.png" });
});

test("ViewerState: a path outside the app home is not shown", async () => {
  const v = new ViewerState([pic("a")], 0, async () => ({ ok: true, path: "/etc/x.png" }), () => "/h/app");
  await v.load();
  assert.equal(v.shown().failed, true);
});

test("openViewer: a full window; a second one closes the first", () => {
  assert.equal(openViewer(null, PICS, 0), null);
  assert.equal(openViewer("/l", [{ digest: "n" }], 0), null, "no picture with a size");
  fake.shared[KEY_VIEWER] = "old";
  openViewer("/l", PICS, 2);
  const o = log.overlays.at(-1);
  assert.deepEqual([o.mod, o.kind, o.frame, o.width, o.height, o.props.view, o.props.i, o.props.log, o.props.pics.length], ["flockbook", "window", "none", 1, 1, "viewer", 2, "/l", 3]);
  assert.deepEqual(log.closed, ["old"]);
  assert.equal(fake.shared[KEY_VIEWER], "o1");
});

test("ViewerView: asks the helper for --view, draws it, ← → Esc, a click on the scrim closes", async () => {
  fake.exec = (cmd, args) => {
    if (args[0] === "version") return jl({ ...header, command: "version" }, { type: "version", commands: ["feed", "picture"] }, end);
    if (args[0] === "picture") {
      const d = JSON.parse(args[args.indexOf("--pic") + 1]).digest;
      return jl(header, d === "b" ? { type: "picture", ok: false, why: "The picture is no longer in the log." }
        : { type: "picture", ok: true, path: `${fake.appHome}/flockbook/pictures/v-${d}.png` }, end);
    }
    return jl(header, end);
  };
  fake.props = { view: "viewer", overlay: "o9", log: "/l", pics: PICS, i: 0 };
  fake.shared[KEY_VIEWER] = "o9";
  const cx = fakeCx();
  const v = new ViewerView(cx);
  assert.ok(cx.timers.some((t) => t.once && t.ms === 16), "focus after the first frame");
  let el = v.render(cx);
  el._h.on_size_change({ width: 1200, height: 800 }, cx);
  el = v.render(cx);
  assert.match(textOf(byId(el, "viewer-pic")), /Loading/);
  await cx.settle(); await cx.settle();
  const asks = log.exec.filter(([, a]) => a[0] === "picture");
  assert.ok(asks.length >= 1 && asks.every(([, a]) => a.includes("--view") && !a.includes("--full")));
  el = v.render(cx);
  const img = (e) => { const f = (x) => (x?.tag === "image" ? x : (x?.kids ?? []).map(f).find(Boolean)); return f(e); };
  assert.equal(img(byId(el, "viewer-pic"))._a.path, "flockbook/pictures/v-a.png");
  assert.equal(textOf(byId(el, "viewer-count")), "1 / 3");
  assert.equal(byId(el, "viewer-prev")._h.on_click, undefined, "← is off at the first");
  // →: the next one (it failed).
  el._h.on_key_down({ key: "right" }, cx); await cx.settle(); await cx.settle();
  el = v.render(cx);
  assert.equal(textOf(byId(el, "viewer-count")), "2 / 3");
  assert.match(textOf(byId(el, "viewer-pic")), /Picture not available/);
  el._h.on_key_down({ key: "left" }, cx);
  assert.equal(v.v.i, 0);
  // A click on the picture does not close; on the scrim it does.
  byId(el, "viewer-pic")._h.on_click({}, { stop_propagation() {} });
  assert.deepEqual(log.closed ?? [], []);
  el._h.on_click({}, { stop_propagation() {} });
  assert.deepEqual(log.closed, ["o9"]);
  assert.equal(fake.shared[KEY_VIEWER], null);
  // Esc closes too.
  el._h.on_key_down({ key: "escape" }, cx);
  assert.deepEqual(log.closed, ["o9", "o9"]);
});

test("ViewerView: one picture has no arrows or counter", () => {
  fake.props = { view: "viewer", overlay: "o2", log: "/l", pics: [pic("a")], i: 0 };
  fake.exec = () => jl(header, end);
  const cx = fakeCx(); const v = new ViewerView(cx);
  v.size = { w: 1000, h: 700 };
  const el = v.render(cx);
  assert.equal(byId(el, "viewer-prev"), null);
  assert.equal(byId(el, "viewer-count"), null);
  assert.ok(byId(el, "viewer-close"));
});
