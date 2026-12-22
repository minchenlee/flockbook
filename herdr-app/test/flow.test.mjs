// The ways through a day with many agents: the next one that waits, answering by keyboard, a message on its way,
// stopping a turn, drafts over a restart, and earlier messages with ↑.
import { test, beforeEach } from "node:test";
import assert from "node:assert/strict";
import { fake, log, reset } from "./stub/herdr.mjs";
import { textOf, byId } from "./stub/ui.mjs";
import { fakeCx } from "./fake-cx.mjs";
import { agent, space } from "./fixtures.mjs";
import { forgetCommands } from "../mods/flockbook/sidecar.js";
import { nextToLook, goNext, waitingElsewhere, noteTab, KEY_AGENT, KEY_RECENT, KEY_STOP } from "../mods/flockbook/state.js";
import { TopView, command } from "../mods/flockbook/top.js";
import { NeedsView } from "../mods/flockbook/needs.js";
import { ChatView } from "../mods/flockbook/chat.js";
import { Composer, sentTexts, RECALL } from "../mods/flockbook/composer.js";
import { Outbox, isCommand, GONE_MS } from "../mods/flockbook/outbox.js";
import { Drafts, draftsPath } from "../mods/flockbook/drafts.js";
import { entries } from "../mods/flockbook/palette.js";

const jl = (...lines) => ({ code: 0, stdout: lines.map((l) => JSON.stringify(l)).join("\n") + "\n", stderr: "" });
const header = (cmd) => ({ type: "header", protocol: 1, sidecar: "0.1.0", cmd });
const end = { type: "end", ok: true };
const tab = (id, extra = {}) => ({ id, index: 1, name: "1", named: false, active: false, status: null, panes: 1, settled: false, ...extra });
const block = (id, view) => ({ id, type: "block", content: { mod: "flockbook", props: { view } } });
const lay = (active) => ({ id: "root", type: "row", children: [block("top", "top"), { id: "screen", type: "stack", active, children: [block("chat", "chat"), block("needs", "needs")] }] });
const T = new Proxy({}, { get: (_t, k) => `#${String(k)}` });
const user = (id, text, extra = {}) => ({ type: "row", id, k: "user", text, ts: 1, ...extra });

let calls, answers, rows;
beforeEach(() => {
  reset(); forgetCommands(); calls = []; rows = [user("u1", "First ask")];
  fake.spaces = [space("sp1", { tabs: [tab("tb-t1", { active: true, status: "working" })] }), space("sp2", { name: "docs", active: false, tabs: [tab("tb-t2"), tab("tb-t3")] })];
  fake.agents = [agent("t1", "working"), agent("t2", "blocked", { space: "sp2", space_name: "docs", tab_name: "notes" }), agent("t3", "blocked", { space: "sp2", space_name: "docs" }), agent("t4", "done", { space: "sp2" })];
  fake.layout = lay("chat");
  answers = {
    version: () => [{ type: "version", commands: ["feed", "send", "queue", "interrupt"] }],
    feed: () => [{ type: "log", agent: "claude", path: "/l/a.jsonl", start: 0, size: 10, cursor: "2.x" }, { type: "splice", at: 0, count: rows.length }, ...rows],
    send: () => [{ type: "done", result: "sent" }],
    interrupt: () => [{ type: "done", result: "sent" }],
    queue: () => [{ type: "queued", agent: "claude", items: [] }],
    card: () => [{ type: "card", kind: "approval", request: "r1", tool: "Bash", command: "git push" }],
    approve: () => [{ type: "done", result: "sent" }],
  };
  fake.exec = (_c, args) => { calls.push(args); return jl(header(args[0]), ...(answers[args[0]]?.(args) ?? []), end); };
});
const ran = (cmd) => calls.filter((a) => a[0] === cmd);

test("⌘J: round the agents that wait, in every workspace; with none, the ones that are done", () => {
  assert.equal(nextToLook().address, "t2");
  command("next");
  assert.deepEqual(log.run[0], ["agent.focus", { terminal: "t2" }]);
  // Herdr then shows that tab.
  fake.spaces = [space("sp2", { tabs: [tab("tb-t2", { active: true })] })];
  assert.equal(nextToLook().address, "t3", "on, not back to the same one");
  fake.agents = [agent("t1", "working"), agent("t2", "idle"), agent("t4", "done")];
  assert.equal(nextToLook().address, "t4");
  fake.agents = [agent("t2", "blocked")]; fake.shared[KEY_AGENT] = "t2"; log.run = [];
  goNext();
  assert.equal(log.run.length, 0);
  assert.equal(log.notify[0].title, "No other agent waits");
});

test("the bar says how many wait out of sight, and nothing when the only one is on screen", () => {
  const el = new TopView(fakeCx()).render(fakeCx());
  assert.equal(textOf(byId(el, "waiting")), "2 waiting");
  byId(el, "waiting")._h.on_click({}, fakeCx());
  assert.deepEqual(log.run[0], ["agent.focus", { terminal: "t2" }]);
  fake.agents = [agent("t1", "blocked")];
  assert.deepEqual(waitingElsewhere(), []);
  assert.equal(byId(new TopView(fakeCx()).render(fakeCx()), "waiting"), null);
});

function needsRig() {
  fake.layout = lay("needs");
  const cx = fakeCx(); let focused = 0;
  cx.focus_handle = () => ({ focus() { focused++; } });
  const v = new NeedsView(cx);
  const el = () => v.render(cx);
  const press = (key, modifiers = {}) => { let stopped = false; el()._h.on_key_down({ key, modifiers }, { ...cx, stop_propagation() { stopped = true; } }); return stopped; };
  return { v, cx, el, press, focused: () => focused };
}
test("Needs you: the keyboard comes with the screen; arrows choose, 1 allows, Enter opens the chat", async () => {
  const { v, cx, el, press, focused } = needsRig();
  v.tick(cx); await cx.settle();
  assert.ok(focused() > 0);
  assert.ok(press("down"));
  assert.equal(v.shown, "t3");
  v.tick(cx); await cx.settle();
  v.cards.entry("t3").since = 0;
  assert.ok(press("1")); await cx.settle();
  assert.deepEqual(ran("approve").map((a) => [a[2], a.includes("--allow")]), [["t3", true]]);
  press("up"); v.cards.entry("t2").since = 0; press("enter");
  assert.deepEqual(log.run.find((r) => r[0] === "agent.focus"), ["agent.focus", { terminal: "t2" }]);
  assert.equal(press("1", { platform: true }), false, "⌘1 stays the tab key");
  assert.match(textOf(byId(el(), "needs-list")), /Needs you 2 /);
});
test("Needs you: answered, the next one takes its place, and a key pressed right then does not answer it", async () => {
  const { v, cx, press } = needsRig();
  v.tick(cx); await cx.settle();
  fake.agents = [agent("t1", "working"), agent("t3", "blocked", { space: "sp2" })];
  v.tick(cx); await cx.settle();
  assert.equal(v.shown, "t3");
  press("1"); press("enter"); await cx.settle();
  assert.equal(ran("approve").length, 0); assert.ok(!log.run.some((r) => r[0] === "agent.focus"));
  v.since = 0; v.cards.entry("t3").since = 0;
  press("1"); await cx.settle();
  assert.equal(ran("approve").length, 1);
});
test("Needs you: an agent that starts to wait does not push away the one you are at", () => {
  fake.agents = [agent("t3", "blocked")];
  const { v, cx } = needsRig(); v.tick(cx);
  fake.agents = [agent("t0", "blocked"), agent("t3", "blocked")]; v.tick(cx);
  assert.equal(v.shown, "t3");
});

test("a sent message shows at once, says when it waits in the agent's queue, and goes when the log has it", async () => {
  const cx = fakeCx(); const v = new ChatView(cx); await cx.settle();
  v.tick(cx); await cx.settle();
  v.render(cx); v.composer.input.set_value("Also check\nthe lint step");
  const p = v.composer.submit(cx);
  assert.match(textOf(byId(v.render(cx), "outbox")), /Also check\nthe lint step.*Sending…/s);
  await p;
  answers.queue = () => [{ type: "queued", agent: "claude", items: ["Also check the lint step"] }];
  v.tick(cx); await cx.settle();
  assert.match(textOf(byId(v.render(cx), "outbox")), /Queued/);
  rows = [...rows, user("u2", "Also check\nthe lint step")]; v.lastPoll = 0;
  v.tick(cx); await cx.settle(); v.tick(cx); await cx.settle();
  assert.equal(byId(v.render(cx), "outbox"), null);
});
test("a message that did not go out is back in the box, not under the list", async () => {
  answers.send = () => [{ type: "done", result: "failed" }];
  const cx = fakeCx(); const v = new ChatView(cx); await cx.settle();
  v.render(cx); v.composer.input.set_value("hello"); await v.composer.submit(cx);
  assert.equal(v.composer.input.value(), "hello");
  assert.equal(byId(v.render(cx), "outbox"), null);
});
test("outbox: the same text again is a new message; two of them take two rows; it never stays for good", () => {
  const o = new Outbox(), old = [user("a", "go on")];
  const m = o.add("t1", "go on", "go on", old, 0), n = o.add("t1", "go on", "go on", old, 0);
  o.sent(m, 0); o.sent(n, 0);
  assert.equal(o.settle("t1", old, {}, 1), false);
  assert.ok(o.settle("t1", [...old, user("b", "go on")], {}, 1));
  assert.equal(o.of("t1").length, 1);
  assert.equal(o.settle("t1", [...old, user("b", "go on")], {}, 2), false, "the row of the first is not the second's");
  o.settle("t1", old, { working: true, kind: "pi" }, GONE_MS * 3);
  assert.equal(o.of("t1").length, 1, "an agent whose queue cannot be read may still take it");
  o.settle("t1", old, {}, GONE_MS * 5);
  assert.equal(o.of("t1").length, 0);
  assert.deepEqual(["/compact", "/model opus", "!ls", "/tmp/a.png look", "fix /it"].map(isCommand), [true, true, true, false, false]);
});

async function composerRig(kind = "claude") {
  const cx = fakeCx(); const bound = []; cx.bind_keys = (b) => bound.push(...b);
  const c = new Composer(cx);
  c.seen = () => ({ agent: kind, path: "/l/a.jsonl" }); c.rows = () => rows;
  c.box(fake.agents[0]); await c.pollStatus(cx);
  return { cx, c, view: () => c.render(fake.agents[0], T) };
}
test("Stop: beside Send while the agent works; one press, one call, for the conversation on screen", async () => {
  const { cx, c, view } = await composerRig();
  assert.ok(byId(view(), "send"));
  byId(view(), "stop")._h.on_click({}, cx); byId(view(), "stop")._h.on_click?.({}, cx); await cx.settle();
  assert.equal(ran("interrupt").length, 1);
  assert.deepEqual(ran("interrupt")[0].slice(1, 7), ["--terminal", "t1", "--expect-kind", "claude", "--expect-path", "/l/a.jsonl"]);
  assert.match(textOf(byId(view(), "stop")), /Stopping/);
  fake.agents[0].status = "idle"; await c.tick(cx);
  assert.equal(byId(view(), "stop"), null);
  assert.equal(c.stopping, null);
});
test("Stop: not for an agent Flockbook cannot stop; ⌘. reaches the chat on screen once", async () => {
  assert.equal(byId((await composerRig("grok")).view(), "stop"), null);
  fake.shared[KEY_STOP] = { address: "t1", at: Date.now() - 1 };
  const cx = fakeCx(); const v = new ChatView(cx); await cx.settle(); v.render(cx);
  v.tick(cx); await cx.settle(); v.tick(cx); await cx.settle();
  assert.equal(ran("interrupt").length, 0, "a press from before");
  command("stop"); v.tick(cx); await cx.settle(); v.tick(cx); await cx.settle();
  assert.equal(ran("interrupt").length, 1);
});

test("Stop: ⌘. then another tab before the chat looks: neither agent is stopped by mistake", async () => {
  fake.agents[1].status = "working";
  const cx = fakeCx(); const v = new ChatView(cx); await cx.settle(); v.render(cx);
  v.tick(cx); await cx.settle(); v.tick(cx); await cx.settle();
  command("stop");
  fake.spaces[0].active = false; fake.spaces[0].tabs[0].active = false; fake.spaces[1].active = true; fake.spaces[1].tabs[0].active = true;
  for (let i = 0; i < 3; i++) { v.tick(cx); v.render(cx); await cx.settle(); }
  assert.equal(v.address, "t2");
  assert.deepEqual(ran("interrupt"), []);
  const first = fake.shared[KEY_STOP].at; while (Date.now() === first);   // presses are told apart by their millisecond
  command("stop"); v.tick(cx); await cx.settle();
  assert.deepEqual(ran("interrupt").map((a) => a[2]), ["t2"], "pressed there, it is that one");
});
test("Stop: ⌘. on another screen does nothing, also not when the chat comes back", async () => {
  const cx = fakeCx(); const v = new ChatView(cx); await cx.settle(); v.render(cx);
  v.tick(cx); await cx.settle(); v.tick(cx); await cx.settle();
  fake.layout = lay("needs"); command("stop"); v.tick(cx); await cx.settle();
  fake.layout = lay("chat"); v.tick(cx); await cx.settle();
  assert.deepEqual(ran("interrupt"), []);
});

test("↑ in an empty box: what you sent, newest first; ↓ forward and out; your own text keeps its arrows", async () => {
  rows = [user("1", "one"), user("2", "two"), { ...user("3", "from an agent"), from: "t9 x" }, user("4", "two")];
  assert.deepEqual(sentTexts(rows), ["two", "one"]);
  const { cx, c, view } = await composerRig();
  const key = (a) => byId(view(), "slash-keys")._h[`on_action:${a}`]({}, cx);
  assert.equal(byId(view(), "slash-keys")._a.key_context, "FlockbookRecall");
  const got = []; for (const a of [RECALL.up, RECALL.up, RECALL.up, RECALL.down, RECALL.down]) { key(a); got.push(c.input.value()); }
  assert.deepEqual(got, ["two", "one", "one", "two", ""]);
  c.input.set_value("mine"); key(RECALL.up);
  assert.equal(c.input.value(), "mine");
  assert.equal(byId(view(), "slash-keys")._a.key_context, undefined);
});

test("a draft comes back after a restart, to its conversation only", async () => {
  let disk = null; fake.readText = (p) => (p === draftsPath() ? disk : null); fake.writeText = (_p, t) => { disk = t; };
  const a = await composerRig();
  a.c.input.set_value("half a thought"); a.c.files = ["/tmp/x.png"]; await a.c.tick(a.cx); await a.c.tick(a.cx);
  assert.match(disk, /half a thought/);
  const other = await composerRig(); other.c.seen = () => ({ agent: "claude", path: "/l/other.jsonl" }); await other.c.tick(other.cx);
  assert.equal(other.c.input.value(), "", "the same terminal, another conversation");
  const b = await composerRig(); await b.c.tick(b.cx);
  assert.equal(b.c.input.value(), "half a thought"); assert.deepEqual(b.c.files, ["/tmp/x.png"]);
  b.c.input.set_value(""); b.c.files = []; b.c.kept.at = 0; await b.c.tick(b.cx);
  assert.doesNotMatch(disk, /half a thought/, "sent or cleared: gone from the file");
});
test("a message sent while you go to another agent leaves no draft of it; text typed after it stays", async () => {
  for (const after of ["", "and then this"]) {
    let disk = null; fake.readText = (p) => (p === draftsPath() ? disk : null); fake.writeText = (_p, t) => { disk = t; };
    const { c, cx } = await composerRig();
    c.seen = (address) => ({ agent: "claude", path: `/l/${address}.jsonl` });
    c.input.set_value("ship it"); await c.tick(cx); await c.tick(cx);
    assert.match(disk, /ship it/);
    const sent = c.submit(cx);
    c.input.set_value(after);
    c.box(agent("t9", "idle")); await sent;
    c.kept.at = 0; await c.tick(cx);
    assert.doesNotMatch(disk, /ship it/);
    if (after) assert.match(disk, /and then this/);
  }
});
test("a restart never overwrites what you already typed; a broken or old file is no draft", async () => {
  fake.readText = () => JSON.stringify([{ path: "/l/a.jsonl", text: "old", files: [], at: Date.now() }]);
  const { c, cx } = await composerRig(); c.input.set_value("new"); await c.tick(cx);
  assert.equal(c.input.value(), "new");
  for (const t of ["{", "{}", JSON.stringify([{ path: "/l/a.jsonl", text: "x", at: 1 }])]) {
    fake.readText = () => t; const d = new Drafts(); await d.load(); assert.equal(d.get("/l/a.jsonl"), null, t);
  }
});

test("⌘K, nothing typed: who waits, then the tab shown before this one, the one on screen last", () => {
  fake.spaces = [space("sp1", { tabs: [tab("a", { active: true }), tab("b"), tab("c"), tab("d", { status: "blocked" })] })]; fake.agents = [];
  noteTab("c"); noteTab("a"); noteTab("a");
  assert.deepEqual(fake.shared[KEY_RECENT], ["a", "c"]);
  assert.deepEqual(entries().filter((e) => e.kind === "tab").map((e) => e.tab), ["d", "c", "b", "a"]);
});

test("no agent in the workspace: a way to start one and a way out", async () => {
  fake.agents = []; const cx = fakeCx(); const v = new ChatView(cx); await cx.settle();
  const el = v.render(cx);
  byId(el, "no-agent-new")._h.on_click({}, cx);
  assert.equal(log.overlays[0].mod, "new-menu");
  assert.ok(byId(el, "no-agent-jump"));
});
