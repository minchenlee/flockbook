// The green check goes when someone looks at the chat, and comes back at the next finish.
import { test, beforeEach } from "node:test";
import assert from "node:assert/strict";
import { fake, reset } from "./stub/herdr.mjs";
import { agent, space } from "./fixtures.mjs";
import { keepSeen, looking } from "../mods/flockbook/seen.js";

const front = { platform: "macos", active: true, visible: true };
let calls, answer;
beforeEach(async () => {
  reset(); calls = []; answer = '{"type":"end","ok":true}';
  const tab = (id, active) => ({ id, index: 1, name: "1", active, status: "done", panes: 1 });
  fake.window = { ...front };
  fake.spaces = [space("sp1", { tabs: [tab("tb1", true), tab("tb2", false)] })];
  fake.agents = [agent("t1", "done", { tab: "tb1", since: 5 }), agent("box/t2", "done", { tab: "tb2", since: 6 })];
  fake.exec = (_bin, argv) => {
    if (argv.includes("version")) return { code: 0, stderr: "", stdout: '{"type":"header","protocol":1}\n{"type":"version","commands":["seen"]}\n{"type":"end","ok":true}\n' };
    calls.push(argv.slice(argv.indexOf("seen"), argv.indexOf("seen") + 3));
    return { code: 0, stderr: "", stdout: `{"type":"header","protocol":1}\n{"type":"done"}\n${answer}\n` };
  };
  fake.shared["flockbook.screen"] = "overview";
  await keepSeen();   // nothing to look at: forgets the test before
  fake.shared["flockbook.screen"] = "chat";
});
const show = (id) => { for (const t of fake.spaces[0].tabs) t.active = t.id === id; };

test("the chat on screen is noted once, and another only when it is opened", async () => {
  await keepSeen(1000); await keepSeen(1300);
  assert.deepEqual(calls, [["seen", "--terminal", "t1"]]);
  show("tb2"); await keepSeen(1600);
  assert.deepEqual(calls[1], ["seen", "--terminal", "box/t2"], "also on another machine");
});

test("each finish is news again; one that is not done is left alone", async () => {
  await keepSeen(1000);
  for (const s of ["idle", "working", "blocked"]) { fake.agents[0].status = s; await keepSeen(1300); }
  assert.equal(calls.length, 1);
  Object.assign(fake.agents[0], { status: "done", since: 9 }); await keepSeen(1600);
  assert.equal(calls.length, 2);
});

test("not from behind another window or app, nor from another screen", () => {
  assert.equal(looking()?.address, "t1");
  fake.shared["flockbook.screen"] = "tab"; assert.equal(looking()?.address, "t1", "its terminal");
  for (const s of ["overview", "needs", "history", "settings"]) { fake.shared["flockbook.screen"] = s; assert.equal(looking(), null, s); }
  fake.shared["flockbook.screen"] = "chat";
  fake.window = { ...front, active: false }; assert.equal(looking(), null);
  fake.window = { ...front, visible: false }; assert.equal(looking(), null);
  // A window that just opened (in the background): Herdr does not say yet.
  fake.window = null; assert.equal(looking(), null, "no window yet");
  fake.window = { platform: "macos", visible: true }; assert.equal(looking(), null, "not known yet");
});

test("a layout that does not show the chat: not looked at, whatever screen was picked last", () => {
  const view = (id) => ({ id, type: "block", content: { mod: "flockbook", props: { view: id } } });
  const screen = (active, hidden = false) => ({ type: "column", children: [{ id: "mine", type: "stack", active, hidden, children: [view("chat"), view("overview")] }] });
  fake.layout = screen("chat"); assert.equal(looking()?.address, "t1");
  fake.layout = screen("overview"); assert.equal(looking(), null, "another child of the stack");
  fake.layout = screen("chat", true); assert.equal(looking(), null, "hidden");
  fake.layout = { type: "column", children: [view("top")] }; assert.equal(looking(), null, "no chat in it");
});

test("a machine that does not answer is asked again, not at every tick", async () => {
  answer = '{"type":"error","code":"core","message":"no"}\n{"type":"end","ok":false}';
  for (const t of [1000, 1300, 5000]) await keepSeen(t);
  assert.equal(calls.length, 1);
  await keepSeen(11_500);
  assert.equal(calls.length, 2);
});
