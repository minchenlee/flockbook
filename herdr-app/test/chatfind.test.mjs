// The chat's find bar with a fake helper: ⌘F, a search, a jump into a part not loaded, Esc back.
import { test, beforeEach } from "node:test";
import assert from "node:assert/strict";
import { fake, reset } from "./stub/herdr.mjs";
import { textOf, calls } from "./stub/ui.mjs";
import { fakeCx } from "./fake-cx.mjs";
import { agent, space } from "./fixtures.mjs";
import { ChatView } from "../mods/flockbook/chat.js";
import { forgetCommands } from "../mods/flockbook/sidecar.js";
import { KEY_FIND, KEY_SCREEN, KEY_WIN_H } from "../mods/flockbook/state.js";
import { textY } from "../mods/flockbook/estimate.js";

const jlEnd = (cmd, end, ...lines) => ({ code: 0, stdout: [{ type: "header", protocol: 1, sidecar: "0.1.0", command: cmd }, ...lines, { type: "end", ok: true, ...end }]
  .map((l) => JSON.stringify(l)).join("\n") + "\n", stderr: "" });
const jl = (cmd, ...lines) => jlEnd(cmd, {}, ...lines);
const P = "/logs/s.jsonl";
const row = (id, k, text) => ({ type: "row", id, k, text, ts: 1 });
const arg = (args, name) => { const i = args.indexOf(name); return i < 0 ? null : args[i + 1]; };

beforeEach(() => {
  reset(); calls.length = 0; forgetCommands();
  fake.spaces = [space()];
  fake.agents = [agent("t1", "working")];
});

function helper(asked) {
  fake.exec = (_cmd, args) => {
    asked.push(args);
    const c = args[0];
    if (c === "version") return jl("version", { type: "version", commands: ["version", "feed", "search"] });
    if (c === "search")
      return jlEnd("search", { path: P, before: 0, size: 9000, hits: 2, more: false, capped: false },
        { type: "hit", row: "a1", k: "assistant", at: [[4, 8]], line: 6000, upto: 6100 },
        { type: "hit", row: "o1", k: "user", at: [[0, 4]], line: 2000, upto: 3000 });
    if (c === "feed" && arg(args, "--before") === "3000")
      return jl("feed", { type: "older", path: P, start: 0, count: 1 }, row("o1", "user", "find the old one"));
    if (c === "feed" && arg(args, "--after"))
      return jl("feed", { type: "newer", path: P, start: 0, end: 5000, more: false, count: 1 }, row("m1", "assistant", "between"));
    if (c === "feed")
      return jl("feed", { type: "log", agent: "claude", path: P, start: 5000, size: 9000, cursor: "c1" }, { type: "splice", at: 0, count: 2 },
        row("u1", "user", "hello"), row("a1", "assistant", "say find me"));
    return { code: 1, stdout: "", stderr: "?" };
  };
}

const keyTimer = (cx) => cx.timers.find((t) => t.ms === 80);

test("⌘F opens the bar; a search counts and marks; Enter jumps into an older part; Esc goes back to the newest", async () => {
  const asked = []; helper(asked);
  const cx = fakeCx(); const v = new ChatView(cx);
  await cx.settle();
  assert.deepEqual(v.feed().rows.map((r) => r.id), ["u1", "a1"]);
  fake.shared[KEY_FIND] = { c: "find", at: 1 };
  keyTimer(cx).f(cx); await cx.settle();
  assert.equal(v.findBar.on, true);
  assert.equal(v.findBar.can, true);
  v.findBar.input.set_value("Find"); v.findBar.input._h.change({}, cx);
  v.findBar.typedAt = 0; keyTimer(cx).f(cx); await cx.settle();
  const s = asked.find((a) => a[0] === "search");
  assert.equal(arg(s, "--q"), "Find"); assert.equal(arg(s, "--before"), null);
  // The newest match is shown, in its row, and marked.
  assert.match(textOf(v.render(cx)), /1 \/ 2/);
  assert.deepEqual(v.findBar.marks("a1"), [{ start: 4, end: 8, current: true }]);
  assert.deepEqual(calls.at(-1), ["scroll_to_item", 1, "center"]);
  assert.equal(v.follow, false);
  // Enter: the older match, in a part not loaded: a jump window.
  v.findBar.input._h.submit({}, cx); await cx.settle();
  assert.equal(arg(asked.find((a) => arg(a, "--before") === "3000"), "--path"), P);
  assert.ok(v.feed().win);
  assert.deepEqual(v.feed().rows.map((r) => r.id), ["o1"]);
  assert.deepEqual(calls.at(-1), ["scroll_to_item", 0, "center"]);
  const shown = textOf(v.render(cx));
  assert.match(shown, /2 \/ 2/); assert.match(shown, /Showing an older part of the conversation/); assert.match(shown, /Back to newest/);
  // The cards and the poll still see the live rows.
  v.lastPoll = 0; await v.poll(cx);
  assert.deepEqual(v.feed().rows.map((r) => r.id), ["o1"], "the window stays while the tail is read");
  // Esc: the bar goes, the window closes, the chat is at the newest again.
  v.findBar.close(cx);
  assert.equal(v.findBar.on, false); assert.equal(v.feed().win, null); assert.equal(v.follow, true);
  assert.deepEqual(v.feed().rows.map((r) => r.id), ["u1", "a1"]);
  assert.equal(v.findBar.marks("a1"), null);
  assert.doesNotMatch(textOf(v.render(cx)), /Find in chat|1 \/ 2/);
});

test("a helper without search: the bar says to update it and asks nothing", async () => {
  const asked = []; helper(asked);
  const exec = fake.exec;
  fake.exec = (c, args) => args[0] === "version" ? jl("version", { type: "version", commands: ["version", "feed"] }) : exec(c, args);
  const cx = fakeCx(); const v = new ChatView(cx);
  await cx.settle();
  fake.shared[KEY_FIND] = { c: "find", at: 2 };
  keyTimer(cx).f(cx); await cx.settle();
  v.findBar.input.set_value("x"); v.findBar.input._h.change({}, cx);
  v.findBar.typedAt = 0; keyTimer(cx).f(cx); await cx.settle();
  assert.ok(!asked.some((a) => a[0] === "search"));
  assert.match(textOf(v.render(cx)), /Update the Flockbook helper to search/);
});

test("⌘F on another screen does nothing: a hidden box must not take the keyboard", async () => {
  const asked = []; helper(asked);
  const cx = fakeCx(); const v = new ChatView(cx);
  await cx.settle();
  fake.shared[KEY_SCREEN] = "overview";
  fake.shared[KEY_FIND] = { c: "find", at: 4 };
  keyTimer(cx).f(cx); await cx.settle();
  assert.equal(v.findBar.on, false);
});

test("another agent closes the bar; ⌘G with the bar closed opens it", async () => {
  const asked = []; helper(asked);
  const cx = fakeCx(); const v = new ChatView(cx);
  await cx.settle();
  fake.shared[KEY_FIND] = { c: "find-next", at: 3 };
  keyTimer(cx).f(cx); await cx.settle();
  assert.equal(v.findBar.on, true);
  v.switchTo("t9");
  assert.equal(v.findBar.on, false);
});

test("a new text drops the search under way: its late answer marks nothing", async () => {
  const asked = []; helper(asked);
  const cx = fakeCx(); const v = new ChatView(cx);
  await cx.settle();
  fake.shared[KEY_FIND] = { c: "find", at: 5 };
  keyTimer(cx).f(cx); await cx.settle();
  v.findBar.input.set_value("Find"); v.findBar.input._h.change({}, cx);
  v.findBar.typedAt = 0; keyTimer(cx).f(cx);
  const old = v.findBar.s;
  assert.ok(old);
  v.findBar.input.set_value("Findx"); v.findBar.input._h.change({}, cx);
  await cx.settle();
  assert.equal(v.findBar.s, null);
  assert.equal(old.matches.length, 0, "the old answer was not applied");
  assert.equal(v.findBar.marks("a1"), null);
});

test("a failed read under the window is asked again; one that moves nothing is not", async () => {
  const asked = []; helper(asked);
  const exec = fake.exec; let fail = true;
  fake.exec = (c, args) => {
    if (args[0] === "feed" && arg(args, "--after") && fail) { asked.push(args); fail = false; return { code: 1, stdout: "", stderr: "busy" }; }
    return exec(c, args);
  };
  const cx = fakeCx(); const v = new ChatView(cx);
  await cx.settle();
  fake.shared[KEY_FIND] = { c: "find", at: 6 };
  keyTimer(cx).f(cx); await cx.settle();
  v.findBar.input.set_value("Find"); v.findBar.input._h.change({}, cx);
  v.findBar.typedAt = 0; keyTimer(cx).f(cx); await cx.settle();
  v.findBar.input._h.submit({}, cx); await cx.settle();
  assert.ok(v.feed().win);
  await v.loadNewer(cx);
  assert.ok(v.feed().win && !v.feed().win.stuck, "an error does not stop the paging");
  await v.loadNewer(cx);
  assert.equal(asked.filter((a) => a[0] === "feed" && arg(a, "--after")).length, 2);
  assert.equal(v.feed().win, null, "the second read reached the tail");
});

test("a match low in a reply taller than the chat: the row is split so the match, not the row's middle, is on screen", async () => {
  const asked = [];
  const table = ["| # | name | state |", "|---|---|---|", ...Array.from({ length: 80 }, (_, i) => `| ${i} | worker-${i} | done |`)].join("\n");
  const long = "Workers:\n\n" + table + "\n\nThe end.";
  const at = long.indexOf("worker-72");
  helper(asked);
  const base = fake.exec;
  fake.exec = (cmd, args) => {
    if (args[0] === "search") { asked.push(args); return jlEnd("search", { path: P, before: 0, size: 9000, hits: 1, more: false, capped: false },
      { type: "hit", row: "a1", k: "assistant", at: [[at, at + 9]], line: 6000, upto: 6100 }); }
    if (args[0] === "feed" && !arg(args, "--before") && !arg(args, "--after")) { asked.push(args); return jl("feed", { type: "log", agent: "claude", path: P, start: 5000, size: 9000, cursor: "c1" },
      { type: "splice", at: 0, count: 3 }, row("u1", "user", "hello"), row("a1", "assistant", long), row("u2", "user", "thanks")); }
    return base(cmd, args);
  };
  const cx = fakeCx(); const v = new ChatView(cx);
  await cx.settle();
  fake.shared[KEY_FIND] = { c: "find", at: 1 };
  keyTimer(cx).f(cx); await cx.settle();
  v.findBar.input.set_value("worker-72"); v.findBar.input._h.change({}, cx);
  v.findBar.typedAt = 0; keyTimer(cx).f(cx); await cx.settle();
  const row1 = v.feed().rows[1], h = v.height(row1);
  const view = v.scroll.viewport_size?.()?.height || (fake.shared[KEY_WIN_H] ?? 800) - 120;
  assert.ok(h > 2 * view, `the reply is taller than the chat (${h} vs ${view})`);
  // The second part of the split row goes to the top; the match is about half a screen under it.
  assert.deepEqual(calls.at(-1), ["scroll_to_item", 2, "top"]);
  const y = textY(row1, v.colWidth(), at, 1, 1) - v.split.cut;
  assert.ok(y > 0 && y < view, `the match is on screen (${y} in ${view})`);
  assert.ok(Math.abs(y - view / 2) < 40, `and near the middle (${y})`);
  // Two list items for the row, their heights add up to the row's; other rows keep their index after it.
  const items = v.items(v.feed().rows);
  assert.deepEqual(items.map((it) => it.key), ["u1", "a1", "a1~part2", "u2"]);
  assert.equal(items[1].h + items[2].h, h);
  assert.equal(v.itemAt(2), 3); assert.equal(v.rowAt(3), 2); assert.equal(v.rowAt(2), 1);
  // Marked, in the second part too (it draws the row again).
  assert.deepEqual(v.findBar.marks("a1"), [{ start: at, end: at + 9, current: true }]);
  assert.match(textOf(v.render(cx)), /1 \/ 1/);
  // Esc joins the row again.
  v.findBar.close(cx);
  assert.equal(v.split, null);
  assert.equal(v.items(v.feed().rows).length, 3);
});

test("a tall reply as the last row, two matches in it: each step cuts it again, under the match", async () => {
  const asked = [];
  const table = ["| # | name |", "|---|---|", ...Array.from({ length: 90 }, (_, i) => `| ${i} | job-${i} |`)].join("\n");
  const at1 = table.indexOf("job-80"), at2 = table.indexOf("job-30");
  helper(asked);
  const base = fake.exec;
  fake.exec = (cmd, args) => {
    if (args[0] === "search") return jlEnd("search", { path: P, before: 0, size: 9000, hits: 2, more: false, capped: false },
      { type: "hit", row: "a1", k: "assistant", at: [[at2, at2 + 6], [at1, at1 + 6]], line: 6000, upto: 6100 });
    if (args[0] === "feed" && !arg(args, "--before") && !arg(args, "--after")) return jl("feed", { type: "log", agent: "claude", path: P, start: 5000, size: 9000, cursor: "c1" },
      { type: "splice", at: 0, count: 2 }, row("u1", "user", "hello"), row("a1", "assistant", table));
    return base(cmd, args);
  };
  const cx = fakeCx(); const v = new ChatView(cx);
  await cx.settle();
  fake.shared[KEY_FIND] = { c: "find", at: 1 };
  keyTimer(cx).f(cx); await cx.settle();
  v.findBar.input.set_value("job-"); v.findBar.input._h.change({}, cx);
  v.findBar.input.set_value("job-"); v.findBar.typedAt = 0; keyTimer(cx).f(cx); await cx.settle();
  const row1 = v.feed().rows[1];
  const view = (fake.shared[KEY_WIN_H] ?? 800) - 120;
  const near = (at) => textY(row1, v.colWidth(), at, 1, 1) - v.split.cut;
  // The newest match is the lower one; item 2 is the second part, past the old item count.
  assert.deepEqual(calls.at(-1), ["scroll_to_item", 2, "top"]);
  assert.ok(Math.abs(near(at1) - view / 2) < 40);
  const cut1 = v.split.cut;
  assert.equal(textOf(v.render(cx)).includes("1 / 2"), true);
  // ↓ (older): the upper match; the same row is cut again, higher up.
  v.findBar.input._h.submit({}, cx); await cx.settle();
  assert.deepEqual(calls.at(-1), ["scroll_to_item", 2, "top"]);
  assert.ok(v.split.cut < cut1);
  assert.ok(Math.abs(near(at2) - view / 2) < 40);
  const items = v.items(v.feed().rows);
  assert.equal(items.length, 3); assert.equal(items[1].h + items[2].h, v.height(row1));
  assert.equal(v.findBar.marks("a1").find((m) => m.current).start, at2);
});
