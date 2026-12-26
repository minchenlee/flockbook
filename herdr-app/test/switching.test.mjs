// Going from chat to chat: each chat reads on its own, keeps its messages, and comes back at once.
import { test } from "node:test";
import assert from "node:assert/strict";
import { fake, log, reset } from "./stub/herdr.mjs";
import { byId } from "./stub/ui.mjs";
import { fakeCx } from "./fake-cx.mjs";
import { agent, space } from "./fixtures.mjs";
import { ChatView } from "../mods/flockbook/chat.js";

const reply = (...rows) => ({ code: 0, stdout: [{ type: "header", protocol: 1 }, ...rows, { type: "end", ok: true }].map((x) => JSON.stringify(x)).join("\n") });
const chat = (name) => reply({ type: "log", agent: "codex", path: "/" + name, cursor: "c-" + name }, { type: "splice", at: 0 }, { type: "row", id: name, k: "user", text: "Hello from " + name, ts: 1 });
const nameOf = (args) => args[args.indexOf("--terminal") + 1];
const turn = () => new Promise((done) => setTimeout(done, 0));

async function open(exec) {
  reset();
  fake.spaces = [space("sp1", { tabs: [{ id: "tb-t1", active: true, panes: 1 }] })];
  show("t1");
  fake.exec = (_exe, args) => (args[0] === "feed" ? exec(args) : reply());
  const cx = fakeCx(), view = new ChatView(cx);
  await turn();
  return { view, cx };
}
const show = (address) => { fake.agents = [agent(address, "idle", { app: "codex", tab: "tb-t1" })]; };
const go = async (view, cx, address) => { show(address); view.tick(cx); await turn(); await turn(); };

test("a chat that does not answer never holds up another chat", async () => {
  let answer;
  const { view, cx } = await open((args) => (nameOf(args) === "t1" ? new Promise((done) => { answer = done; }) : chat("t2")));
  assert.ok(byId(view.render(cx), "loading"));
  await go(view, cx, "t2");
  assert.deepEqual(view.feed().rows.map((r) => r.id), ["t2"]);
  assert.ok(!byId(view.render(cx), "loading"));
  // The late answer goes to its own chat, and is there on the way back.
  answer(chat("t1"));
  await turn();
  assert.deepEqual(view.feed().rows.map((r) => r.id), ["t2"]);
  show("t1"); view.tick(cx);
  assert.deepEqual(view.feed().rows.map((r) => r.id), ["t1"]);
});

test("a read that never ends is given up, and its late answer is dropped", async (t) => {
  const answers = [];
  const { view, cx } = await open(() => new Promise((done) => { answers.push(done); }));
  await view.poll(cx);
  assert.equal(answers.length, 1, "one read at a time");
  const real = Date.now;
  t.after(() => { Date.now = real; });
  Date.now = () => real() + 10 * 60000;
  view.poll(cx); await turn();
  assert.equal(answers.length, 2);
  answers[1](chat("new")); await turn();
  answers[0](chat("old")); await turn();
  assert.deepEqual(view.feed().rows.map((r) => r.id), ["new"]);
});

test("a chat view made again shows the messages it had, then reads only what is new", async () => {
  const { cx } = await open((args) => chat(nameOf(args)));
  let answer;
  log.exec.length = 0;
  fake.exec = (_exe, args) => (args[0] === "feed" ? new Promise((done) => { answer = done; }) : reply());
  const again = new ChatView(cx);
  assert.deepEqual(again.feed().rows.map((r) => r.id), ["t1"]);
  assert.ok(!byId(again.render(cx), "loading"));
  await turn();
  const [, args] = log.exec.find(([, a]) => a[0] === "feed");
  assert.equal(args[args.indexOf("--cursor") + 1], "c-t1");
  answer(reply({ type: "log", agent: "codex", path: "/t1", cursor: "c2" }, { type: "splice", at: 1 }, { type: "row", id: "t1b", k: "user", text: "More", ts: 2 }));
  await turn();
  assert.deepEqual(again.feed().rows.map((r) => r.id), ["t1", "t1b"]);
});
