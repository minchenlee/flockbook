// Following the newest message: only from the real end of the chat, never because part of a long reply shows.
import { test } from "node:test";
import assert from "node:assert/strict";
import { fake, reset } from "./stub/herdr.mjs";
import * as ui from "./stub/ui.mjs";
import { calls } from "./stub/ui.mjs";
import { fakeCx } from "./fake-cx.mjs";
import { agent, space } from "./fixtures.mjs";
import { ChatView } from "../mods/flockbook/chat.js";

const jl = (...rows) => ({ code: 0, stdout: [{ type: "header", protocol: 1 }, { type: "log", agent: "codex", path: "/t1", cursor: "c" + rows.length + JSON.stringify(rows).length }, ...rows, { type: "end", ok: true }].map((x) => JSON.stringify(x)).join("\n") });
const long = (n) => ({ type: "row", id: "a1", k: "assistant", text: "A long reply.\n\n".repeat(n), ts: 1 });

// The chat with one reply, taller than the 600 px on screen; `at` is where the list is.
async function open() {
  reset(); calls.length = 0;
  fake.spaces = [space("sp1", { tabs: [{ id: "tb-t1", active: true, panes: 1 }] })];
  fake.agents = [agent("t1", "working", { app: "codex", tab: "tb-t1" })];
  fake.exec = (_e, args) => (args[0] === "feed" ? jl({ type: "splice", at: 0 }, long(100)) : jl());
  const cx = fakeCx(), v = new ChatView(cx); await cx.settle(); v.width = 900;
  const at = { y: 3000, view: 600, all: 3600 };
  Object.assign(v.scroll, { offset: () => ({ x: 0, y: at.y }), viewport_size: () => ({ width: 900, height: at.view }), content_size: () => ({ width: 900, height: at.all }) });
  await v.tick(cx);
  // What the app does on a frame: draws the rows on screen (here the one reply).
  const frame = async () => { v.render(cx); ui.lastList._args.render({ start: 0, end: 1 }); await v.tick(cx); };
  const wheel = (dy) => { const box = find(v.render(cx), (e) => e._h?.on_scroll_wheel || e._a?.on_scroll_wheel); (box._h?.on_scroll_wheel ?? box._a.on_scroll_wheel)({ delta: { x: 0, y: dy } }, cx); };
  const grow = async (n) => { fake.exec = (_e, args) => (args[0] === "feed" ? jl({ type: "splice", at: 0 }, long(n)) : jl()); calls.length = 0; await v.poll(cx); await cx.settle(); return calls.filter((c) => c[0] === "scroll_to_item").length; };
  return { v, cx, at, frame, wheel, grow };
}
const find = (e, ok) => { if (!e || typeof e !== "object") return null; if (ok(e)) return e; for (const k of e.kids ?? []) { const r = find(k, ok); if (r) return r; } return null; };

test("scrolled up inside a long last reply, new text does not pull the chat down", async () => {
  const { v, at, frame, wheel, grow } = await open();
  await frame(); assert.equal(v.follow, true);
  wheel(40); at.y = 2000; await frame();
  assert.equal(v.follow, false, "the reply is still on screen, its end is not");
  assert.equal(await grow(110), 0);
});

test("back at the end, the chat follows again", async () => {
  const { v, at, frame, wheel, grow } = await open();
  wheel(40); at.y = 2000; await frame();
  at.y = 2999.5; await frame();
  assert.equal(v.follow, true);
  assert.ok(await grow(110) > 0);
});

test("the newest is the item after the last row, so a reply that grew does not go to its own top", async () => {
  const { v, frame, grow } = await open();
  await frame(); await grow(110);
  const { n, sizes, key } = ui.lastList._args;
  assert.deepEqual([n, sizes.length, sizes.at(-1)], [2, 2, 1]);
  assert.notEqual(key(1), key(0));
  assert.deepEqual(calls.filter((c) => c[0] === "scroll_to_item").at(-1), ["scroll_to_item", 1, "top"]);
});

test("older messages loaded above a long reply: the same text stays on screen", async () => {
  const { v, cx, at, frame } = await open();
  const row = v.feed().rows[0], h = v.height(row);
  Object.assign(v.feed(), { rows: [{ id: "o1", k: "user", text: "Older", ts: 0 }, { id: "o2", k: "assistant", text: "Older answer", ts: 0 }, row] });
  const above = v.heightOf(2);
  for (const y of [0, 500, h - 700]) {
    v.follow = false; calls.length = 0;
    v.toRow(2, y); v.render(cx);
    const [, i, how] = calls.at(-1), { sizes } = ui.lastList._args;
    assert.equal(how, "center");
    assert.equal(sizes.reduce((a, b) => a + b, 0), above + h + 1, "no other row moves");
    const middle = sizes.slice(0, i).reduce((a, b) => a + b, 0) + sizes[i] / 2;
    assert.ok(Math.abs(middle - at.view / 2 - (above + y)) < 0.01, `${y}: ${middle - at.view / 2 - above}`);
  }
});

test("dragging the scrollbar up stops following too; a chat that only got longer does not", async () => {
  const { v, at, frame, grow } = await open();
  await frame();
  at.all = 4000; await frame();
  assert.equal(v.follow, true, "the reply grew: still following");
  at.y = 3400; await frame();
  at.y = 1500; await frame();
  assert.equal(v.follow, false);
  assert.equal(await grow(110), 0);
});
