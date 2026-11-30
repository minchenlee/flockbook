import { test } from "node:test";
import assert from "node:assert/strict";
import { fitSize, stripLayout, stripHit, imageSource, drawable, showsPictures, PictureLoader, BUSY, STALE_MS } from "../mods/flockbook/pictures.js";
import { PIC_H, PIC_FOLDED_H, PIC_GAP, MORE_W } from "../mods/flockbook/metrics.js";

const pic = (width, height, n = 0) => ({ digest: `d${n}`, offset: n, index: 0, width, height });

test("fitSize: scales down to the box, never up, whole px, at least 1", () => {
  assert.deepEqual(fitSize(pic(400, 200), 480, 120), { w: 240, h: 120 });
  assert.deepEqual(fitSize(pic(2880, 1800), 480, 120), { w: 192, h: 120 });
  assert.deepEqual(fitSize(pic(100, 50), 480, 120), { w: 100, h: 50 });
  assert.deepEqual(fitSize(pic(4000, 2), 480, 120), { w: 480, h: 1 });
  assert.deepEqual(fitSize(pic(3000, 400), 480, 120), { w: 480, h: 64 });
  assert.equal(fitSize(pic(100, 0), 480, 120), null);
  assert.equal(fitSize(null, 480, 120), null);
});

test("drawable / showsPictures: only pictures with a size", () => {
  assert.equal(drawable([pic(1, 1), pic(0, 4), null, { width: 3 }]).length, 1);
  assert.equal(showsPictures({ pics: [pic(0, 0)] }), false);
  assert.equal(showsPictures({ pics: [pic(10, 10)] }), true);
  assert.equal(showsPictures({}), false);
});

test("stripLayout: tiles left to right with a gap; the strip as high as its highest", () => {
  const l = stripLayout([pic(400, 200, 1), pic(100, 300, 2)], 700);
  assert.deepEqual(l.tiles, [{ i: 0, x: 0, y: 0, w: 240, h: 120 }, { i: 1, x: 240 + PIC_GAP, y: 0, w: 40, h: 120 }]);
  assert.equal(l.w, 240 + PIC_GAP + 40); assert.equal(l.h, PIC_H); assert.equal(l.more, null);
  assert.deepEqual(stripLayout([], 700), { w: 0, h: 0, tiles: [], more: null, maxH: PIC_H });
});

test("stripLayout: a tiny picture stays its size; a wide one is cut to the width", () => {
  assert.deepEqual(stripLayout([pic(16, 16)], 700).tiles[0], { i: 0, x: 0, y: 0, w: 16, h: 16 });
  const narrow = stripLayout([pic(1000, 100)], 300);
  assert.deepEqual(narrow.tiles[0], { i: 0, x: 0, y: 0, w: 300, h: 30 });
});

test("stripLayout: a new line when the next one does not fit", () => {
  const l = stripLayout([pic(240, 120, 1), pic(240, 120, 2), pic(60, 60, 3)], 400);
  assert.deepEqual(l.tiles.map((t) => [t.x, t.y]), [[0, 0], [0, 120 + PIC_GAP], [240 + PIC_GAP, 120 + PIC_GAP]]);
  assert.equal(l.h, 2 * 120 + PIC_GAP);
  assert.equal(l.w, 240 + PIC_GAP + 60);
});

test("stripLayout: at most 8, then a +N tile as high as the highest", () => {
  const nine = Array.from({ length: 11 }, (_, n) => pic(50, 50, n));
  const l = stripLayout(nine, 2000);
  assert.equal(l.tiles.length, 8);
  assert.deepEqual(l.more, { n: 3, x: 8 * (50 + PIC_GAP), y: 0, w: MORE_W, h: 50 });
  const tiny = stripLayout(Array.from({ length: 9 }, (_, n) => pic(10, 10, n)), 2000);
  assert.equal(tiny.more.h, 24, "the +N tile is at least 24 high");
});

test("stripLayout: a folded tool group is 48 high, an open one 120", () => {
  assert.equal(stripLayout([pic(400, 200)], 700, true).h, PIC_FOLDED_H);
  assert.deepEqual(stripLayout([pic(400, 200)], 700, true).tiles[0], { i: 0, x: 0, y: 0, w: 96, h: 48 });
  assert.equal(stripLayout([pic(400, 200)], 700, false).h, PIC_H);
});

test("stripHit: a tile, the +N tile, a gap", () => {
  const l = stripLayout(Array.from({ length: 9 }, (_, n) => pic(50, 50, n)), 2000);
  assert.deepEqual(stripHit(l, 1, 1), { i: 0 });
  assert.deepEqual(stripHit(l, 56 + 10, 10), { i: 1 });
  assert.equal(stripHit(l, 52, 10), null, "the gap");
  assert.deepEqual(stripHit(l, l.more.x + 2, 2), { more: true });
  assert.equal(stripHit(l, 1, 51), null);
});

test("imageSource: a file under the home, by its path against it; else null", () => {
  const h = "/home/test/.config/herdr-app";
  assert.equal(imageSource(`${h}/flockbook/pictures/a.png`, h), "flockbook/pictures/a.png");
  assert.equal(imageSource(`${h}/flockbook/pictures/a.png`, h + "/"), "flockbook/pictures/a.png");
  assert.equal(imageSource("/tmp/a.png", h), null);
  assert.equal(imageSource(`${h}-other/a.png`, h), null);
  assert.equal(imageSource(`${h}/flockbook/../../a.png`, h), null);
  assert.equal(imageSource(`${h}//a.png`, h), null);
  assert.equal(imageSource(`${h}/a.png`, ""), null);
  assert.equal(imageSource(null, h), null);
});

test("PictureLoader: at most BUSY at a time, the newest wanted first; a done one is drawn", async () => {
  let now = 1000; const asked = []; const wait = [];
  const L = new PictureLoader((log, p, box) => { asked.push(p.digest); return new Promise((r) => wait.push(() => r({ type: "picture", ok: true, path: `/h/pics/${p.digest}.png` }))); },
    () => "/h", () => now);
  const box = { w: 100, h: 100 };
  for (const n of [1, 2, 3]) { L.want("/l", pic(10, 10, n), box); now++; }
  assert.deepEqual(L.want("/l", pic(10, 10, 1), box), {});
  let notified = 0;
  const run = L.tick(() => notified++);
  assert.equal(BUSY, 2);
  assert.deepEqual(asked, ["d1", "d3"], "d1 was wanted again last, then d3");
  L.tick(); assert.equal(asked.length, 2, "no third while two are busy");
  wait.forEach((f) => f()); await run;
  assert.equal(notified, 2);
  assert.deepEqual(L.want("/l", pic(10, 10, 1), box), { src: "pics/d1.png" });
  const last = L.tick(); wait.at(-1)();
  await last;
  assert.deepEqual(asked, ["d1", "d3", "d2"]);
});

test("PictureLoader: a failure, or a file outside the home, is not asked again", async () => {
  const asked = [];
  const L = new PictureLoader((log, p) => { asked.push(p.digest); return p.digest === "d1" ? null : { ok: true, path: "/elsewhere/x.png" }; }, () => "/h", () => 5);
  const box = { w: 10, h: 10 };
  L.want("/l", pic(1, 1, 1), box); L.want("/l", pic(1, 1, 2), box);
  await L.tick();
  assert.deepEqual(L.want("/l", pic(1, 1, 1), box), { failed: true });
  assert.deepEqual(L.want("/l", pic(1, 1, 2), box), { failed: true });
  await L.tick();
  assert.equal(asked.length, 2);
});

test("PictureLoader: one no frame wanted for STALE_MS leaves the queue; forget drops other logs", async () => {
  let now = 0; const asked = [];
  const L = new PictureLoader((log, p) => { asked.push(p.digest); return { ok: true, path: "/h/a.png" }; }, () => "/h", () => now);
  const box = { w: 10, h: 10 };
  L.want("/l", pic(1, 1, 1), box);
  now = STALE_MS + 1;
  await L.tick();
  assert.deepEqual(asked, []);
  L.want("/l", pic(1, 1, 2), box); await L.tick();
  L.forget("/other");
  assert.equal(L.state.size, 0, "a ready one of another log goes");
});
