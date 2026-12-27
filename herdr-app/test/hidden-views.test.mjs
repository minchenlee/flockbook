// A view that is not on screen asks the helper nothing: another screen of the stack, a stack of
// another layout that holds these views, or the window down. Shown again, it catches up at once.
import { test, beforeEach } from "node:test";
import assert from "node:assert/strict";
import { fake, log, reset } from "./stub/herdr.mjs";
import { calls } from "./stub/ui.mjs";
import { fakeCx } from "./fake-cx.mjs";
import { agent, space } from "./fixtures.mjs";
import { ChatView } from "../mods/flockbook/chat.js";
import { NeedsView } from "../mods/flockbook/needs.js";
import { startTop, command } from "../mods/flockbook/top.js";
import { viewOnScreen } from "../mods/flockbook/state.js";
import { forgetCommands } from "../mods/flockbook/sidecar.js";
import { KEY_JUMP, KEY_ON } from "../mods/flockbook/resources.js";

const jl = (...lines) => ({ code: 0, stdout: lines.map((l) => JSON.stringify(l)).join("\n") + "\n", stderr: "" });
const header = (command) => ({ type: "header", protocol: 1, sidecar: "0.1.0", command });
const end = { type: "end", ok: true };
const fb = (id, view) => ({ id, type: "block", content: { mod: "flockbook", props: { view } } });
const blank = (id) => ({ id, type: "block", content: { mod: "other", props: { view: "blank" } } });

// This mod's own layout: the bar, then the screens in the stack "screen".
const own = (active) => ({ id: "root", type: "row", children: [
  { id: "sidebar", type: "column", hidden: true, children: [fb("side", "side")] },
  { id: "work", type: "column", children: [fb("top", "top"),
    { id: "screen", type: "stack", active, children: [fb("chat", "chat"), fb("needs", "needs"), fb("overview", "overview"), { id: "tab", type: "column", children: [] }] }] }] });
// Another layout that holds the screens in a stack of its own ("view"), beside a stack "screen" of
// blank blocks that only takes this mod's layout.select. No bar.
const other = (view, deck = "desktop", hidden = false) => ({ id: "root", type: "row", children: [
  { id: "deck", type: "stack", active: deck, children: [
    { id: "desktop", type: "column", hidden, children: [
      { id: "view", type: "stack", active: view, children: [{ id: "view-tab", type: "block", content: { tab: "active" } }, fb("view-chat", "chat"), fb("view-needs", "needs"), fb("view-overview", "overview")] }] },
    { id: "grid", type: "column", children: [] }] },
  { id: "screen", type: "stack", active: "chat", children: [blank("tab"), blank("chat"), blank("needs"), blank("overview")] }] });

// The calls a view made (the update check, at most hourly from startTop, is not one of them).
const asked = () => log.exec.map(([, args]) => args[0]).filter((c) => c !== "update-check");

beforeEach(() => {
  reset(); calls.length = 0; forgetCommands();
  fake.spaces = [space()];
  fake.agents = [agent("t1", "working")];
  fake.window = { platform: "linux", titlebar: "none", buttons: false, maximized: false, fullscreen: false, active: true, visible: true };
});

test("viewOnScreen: the view's block on the shown path, in whatever layout holds it", () => {
  assert.equal(viewOnScreen("chat"), null, "no layout: a window of its own");
  fake.layout = own("chat");
  assert.equal(viewOnScreen("chat"), true);
  assert.equal(viewOnScreen("needs"), false);
  assert.equal(viewOnScreen("side"), false, "in the hidden sidebar");
  assert.equal(viewOnScreen("top"), true);
  fake.layout = own("tab"); fake.shared["flockbook.screen"] = "chat";
  assert.equal(viewOnScreen("chat"), false, "the live tree decides, whatever flockbook.screen says");
  fake.layout = other("view-tab");
  assert.equal(viewOnScreen("chat"), false, "another layout's stack shows the panes; its blank `screen` stack is not the chat");
  fake.layout = other("view-chat");
  assert.equal(viewOnScreen("chat"), true);
  assert.equal(viewOnScreen("needs"), false);
  assert.equal(viewOnScreen("top"), null, "no bar in that layout");
  fake.layout = other("view-chat", "grid");
  assert.equal(viewOnScreen("chat"), false, "another screen of the layout");
  fake.layout = other("view-chat", "desktop", true);
  assert.equal(viewOnScreen("chat"), false, "hidden on the way");
});

// A feed answer with these rows (ids), the cursor named after the last one.
const rows = (...ids) => jl(header("feed"), { type: "log", agent: "claude", path: "/logs/s.jsonl", start: 0, size: 10, cursor: `c-${ids.at(-1)}`, model: "m" },
  { type: "splice", at: 0, count: ids.length }, ...ids.map((id, i) => ({ type: "row", id, k: i % 2 ? "assistant" : "user", text: id, ts: i })), end);

test("chat: not on screen, it asks the helper nothing, from the start; shown again, it reads at once and opens at the end", async () => {
  fake.exec = (_c, args) => (args[0] === "feed" ? rows("u1") : jl(header(args[0]), end));
  fake.layout = other("view-tab");
  const cx = fakeCx(); const v = new ChatView(cx); await cx.settle(); v.width = 900;
  for (let i = 0; i < 5; i++) { v.lastPoll = 0; v.composer.statusAt = 0; await v.tick(cx); await cx.settle(); }
  assert.deepEqual(asked(), [], "the panes are shown: no feed, status, card or glance, not even when it starts");
  v.follow = false; v.lastPoll = Date.now(); calls.length = 0;
  fake.layout = other("view-chat");
  await v.tick(cx); await cx.settle();
  assert.ok(asked().includes("feed"), "shown again: the feed is read at once, not after the usual wait");
  assert.equal(v.follow, true, "and it opens at the newest row");
  assert.ok(calls.some((c) => c[0] === "scroll_to_item"));
  log.exec.length = 0;
  fake.window.visible = false;
  v.lastPoll = 0; v.composer.statusAt = 0; await v.tick(cx); await cx.settle();
  assert.deepEqual(asked(), [], "the window down: nothing either");
});

test("chat: the window brought back is a way in for Since you left, and keeps the place you were reading", async () => {
  fake.exec = (_c, args) => (args[0] === "feed" ? rows("u1", "a1") : jl(header(args[0]), end));
  fake.layout = other("view-chat");
  const cx = fakeCx(); const v = new ChatView(cx); await cx.settle(); v.width = 900;
  await v.tick(cx); await cx.settle();
  v.arriving = 0; v.follow = false; v.lastPoll = Date.now();
  fake.window.visible = false; await v.tick(cx); await cx.settle();
  log.exec.length = 0; calls.length = 0;
  fake.window.visible = true; await v.tick(cx); await cx.settle();
  assert.ok(v.arriving > 0, "it waits for a glance from after it came back before it marks anything seen");
  assert.equal(v.follow, false, "reading older rows: still there");
  assert.ok(!calls.some((c) => c[0] === "scroll_to_item"));
  assert.ok(asked().includes("feed"), "and it reads at once");
});

test("chat: in this mod's own layout, the chat reads while it is the shown screen", async () => {
  fake.exec = (_c, args) => jl(header(args[0]), end);
  fake.layout = own("needs"); fake.shared["flockbook.screen"] = "needs";
  const cx = fakeCx(); const v = new ChatView(cx); await cx.settle();
  v.lastPoll = 0; await v.tick(cx); await cx.settle();
  assert.deepEqual(asked(), []);
  fake.layout = own("chat"); fake.shared["flockbook.screen"] = "chat";
  await v.tick(cx); await cx.settle();
  assert.ok(asked().includes("feed"));
});

test("chat: Show in chat waits for the chat on screen and its first read, then finds a row added meanwhile", async () => {
  let list = ["u1", "a1"];
  fake.exec = (_c, args) => (args[0] === "feed" ? rows(...list) : jl(header(args[0]), end));
  fake.layout = own("chat");
  const cx = fakeCx(); const v = new ChatView(cx); await cx.settle(); v.width = 900;
  await v.tick(cx); await cx.settle();
  fake.layout = own("overview"); await v.tick(cx); await cx.settle();
  list = ["u1", "a1", "u2", "a2"];
  fake.shared[KEY_JUMP] = { terminal: "t1", row: "u2", at: Date.now() };
  await v.tick(cx); await cx.settle();
  assert.equal(v.pendingJump, null, "not taken while the chat is away");
  calls.length = 0;
  fake.layout = own("chat");
  await v.tick(cx); await cx.settle();
  await v.tick(cx); await cx.settle();
  assert.deepEqual(log.notify, [], "no 'not found' from the rows read before");
  assert.deepEqual(calls.filter((c) => c[0] === "scroll_to_item").at(-1), ["scroll_to_item", 2, "top"], "the row read on the way in");
  assert.equal(v.pendingJump, null);
});

test("needs: the waiting agent's card is asked only while Needs you is on screen", async () => {
  fake.agents = [agent("t1", "blocked")];
  fake.exec = (_c, args) => jl(header(args[0]), end);
  fake.layout = other("view-chat");
  const cx = fakeCx(); const v = new NeedsView(cx); await cx.settle();
  log.exec.length = 0;
  v.cards.entry("t1").at = 0; v.tick(cx); await cx.settle();
  assert.deepEqual(asked(), []);
  fake.layout = other("view-needs");
  v.tick(cx); await cx.settle();
  assert.deepEqual(asked(), ["card"]);
});

test("the Resources badge is asked by the bar alone, while it is on screen", async () => {
  fake.exec = (_c, args) => args[0] === "version"
    ? jl(header("version"), { type: "version", commands: ["version", "resources"] }, end)
    : jl(header(args[0]), end);
  fake.layout = own("chat");
  const screen = fakeCx(); startTop(screen, {}, "chat"); await screen.settle();
  assert.equal(screen.timers.find((t) => t.ms === 3000), undefined, "a screen under the bar draws no badge: it asks nothing");
  assert.ok(!asked().includes("resources"));
  fake.layout = { ...own("chat"), children: [own("chat").children[0], { ...own("chat").children[1], hidden: true }] };
  const cx = fakeCx(); startTop(cx, {}, "top"); await cx.settle();
  const badge = cx.timers.find((t) => t.ms === 3000);
  badge.f(cx); await cx.settle();
  assert.ok(!asked().includes("resources"), "the bar hidden");
  fake.layout = own("chat");
  badge.f(cx); await cx.settle();
  assert.ok(asked().includes("resources"));
});

test("Needs you, Overview and History stay when they are opened for the first time; a new tab still goes to its chat", () => {
  fake.layout = null;
  const picked = () => log.run.filter(([n]) => n === "layout.select").map(([, a]) => a.child);
  const start = (view) => { const cx = fakeCx(); log.run.length = 0; startTop(cx, {}, view); return () => cx.timers.find((t) => t.ms === 300).f(cx); };
  for (const view of ["needs", "overview", "history"]) {
    fake.spaces = [space("sp1", { tabs: [{ id: "tb-t1", index: 1, name: "1", active: true, status: "idle", panes: 1 }] })];
    const sync = start(view);
    sync(); assert.deepEqual(picked(), [], view);
    fake.spaces[0].tabs[0].id = "tb-t9";
    sync(); assert.equal(picked().length, 1, view + ": another tab");
  }
  start("top")(); assert.equal(picked().length, 1, "the bar puts the tab's screen up at the start");
});

test("the Resources key works in a layout without the bar, which never asked the helper", async () => {
  fake.exec = (_c, args) => args[0] === "version"
    ? jl(header("version"), { type: "version", commands: ["version", "resources"] }, end)
    : jl(header(args[0]), end);
  fake.layout = other("view-tab");
  await command("resources");
  assert.equal(fake.shared[KEY_ON], true);
  assert.ok(log.overlays.length > 0, "the Resources window opens");
});

test("chat: Show in chat after the chat was away keeps waiting through a failed read and follows a new log", async () => {
  let answer = () => rows("u1", "a1");
  fake.exec = (_c, args) => (args[0] === "feed" ? answer() : jl(header(args[0]), end));
  fake.layout = own("chat");
  const cx = fakeCx(); const v = new ChatView(cx); await cx.settle(); v.width = 900;
  await v.tick(cx); await cx.settle();
  fake.layout = own("overview"); await v.tick(cx); await cx.settle();
  fake.shared[KEY_JUMP] = { terminal: "t1", row: "u9", at: Date.now() };
  answer = () => ({ code: 1, stdout: "", stderr: "busy" });
  fake.layout = own("chat");
  await v.tick(cx); await cx.settle();
  await v.tick(cx); await cx.settle();
  assert.deepEqual(log.notify, [], "a failed read is not the read it waits for");
  assert.ok(v.pendingJump);
  // The agent started a new log while the chat was away: the row is in it.
  answer = () => jl(header("feed"), { type: "log", agent: "claude", path: "/logs/new.jsonl", start: 0, size: 10, cursor: "n1", model: "m" },
    { type: "splice", at: 0, count: 2 }, { type: "row", id: "u9", k: "user", text: "q", ts: 1 }, { type: "row", id: "a9", k: "assistant", text: "a", ts: 2 }, end);
  v.lastPoll = 0; await v.tick(cx); await cx.settle();
  await v.tick(cx); await cx.settle();
  assert.equal(v.pendingJump, null);
  assert.deepEqual(log.notify, []);
  assert.deepEqual(calls.filter((c) => c[0] === "scroll_to_item").at(-1), ["scroll_to_item", 0, "top"]);
});

test("the Resources key asks the helper again after it could not answer", async () => {
  fake.exec = () => ({ code: 127, stdout: "", stderr: "missing" });
  fake.layout = other("view-tab");
  await command("resources");
  assert.equal(log.overlays.length, 0);
  fake.exec = (_c, args) => args[0] === "version"
    ? jl(header("version"), { type: "version", commands: ["version", "resources"] }, end)
    : jl(header(args[0]), end);
  await command("resources");
  assert.equal(fake.shared[KEY_ON], true);
  assert.ok(log.overlays.length > 0);
});
