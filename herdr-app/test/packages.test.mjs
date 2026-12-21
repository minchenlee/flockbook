// The gallery mods in packages/: their copies match this mod (scripts/mod-packages.mjs), and each opens on its own.
import { test, beforeEach } from "node:test";
import assert from "node:assert/strict";
import { readFileSync } from "node:fs";
import { fake, log, reset } from "./stub/herdr.mjs";
import { fakeCx } from "./fake-cx.mjs";
import { PACKAGES, problems } from "../../scripts/mod-packages.mjs";

beforeEach(() => reset());

test("each package's copies are the Flockbook mod's files (run node scripts/mod-packages.mjs)", () => {
  assert.deepEqual(PACKAGES.flatMap(problems), []);
});

test("each package's palette entry opens that package", () => {
  for (const { name } of PACKAGES) {
    const mod = JSON.parse(readFileSync(new URL(`../../packages/${name}/mods/${name}/mod.json`, import.meta.url), "utf8"));
    assert.equal(mod.place, "none");
    assert.ok(mod.palette.some((p) => p.command === "mod.open" && p.args?.name === name), name);
  }
});

test("Flockbook Resources: the palette's popup opens the Resources window of this mod and closes itself", async () => {
  const { default: Main } = await import("../../packages/flockbook-resources/mods/flockbook-resources/main.js");
  fake.props = { overlay: "launcher" };
  const m = new Main(); m.init({}, fakeCx());
  const opened = log.overlays.at(-1);
  assert.equal(opened.mod, "flockbook-resources");
  assert.equal(opened.props.view, "resources");
  // No chat to sit beside and no window size: a centered window that stays where it is dragged.
  assert.equal(opened.kind, "window");
  assert.equal(opened.key, "flockbook-resources");
  assert.equal(opened.at, undefined);
  assert.equal(opened.width, 320);
  assert.ok(opened.height > 0 && opened.height <= 1);
  assert.deepEqual(log.closed, ["launcher"]);
});

test("Flockbook Resources: built once with no overlay (herdr-app check), it opens nothing", async () => {
  const { default: Main } = await import("../../packages/flockbook-resources/mods/flockbook-resources/main.js");
  fake.props = {};
  const m = new Main(); m.init({}, fakeCx()); m.render(fakeCx());
  assert.equal(log.overlays.length, 0);
});

test("Flockbook Resources: the window draws with no agent", async () => {
  const { default: Main } = await import("../../packages/flockbook-resources/mods/flockbook-resources/main.js");
  fake.props = { view: "resources", overlay: "o1", drawer: false };
  const m = new Main(); m.init({}, fakeCx());
  assert.ok(m.render(fakeCx()));
});

import { agent, space } from "./fixtures.mjs";
import { textOf, byId } from "./stub/ui.mjs";

test("Flockbook Needs you: the palette's popup opens a Needs you tab with this mod, then closes itself", async () => {
  const { default: Main } = await import("../../packages/flockbook-needs/mods/flockbook-needs/main.js");
  fake.spaces = [space("sp1", { tabs: [{ id: "t1", active: true, name: "1" }] })];
  fake.props = { overlay: "launcher" };
  const m = new Main(); m.init({}, fakeCx());
  assert.deepEqual(log.run.at(-1), ["tab.new", { space: "sp1", name: "Needs you", mod: "flockbook-needs", props: { view: "needs" }, focus: true }]);
  assert.deepEqual(log.closed, ["launcher"]);
});

test("Flockbook Needs you: with its tab already there, the palette shows that tab", async () => {
  const { default: Main } = await import("../../packages/flockbook-needs/mods/flockbook-needs/main.js");
  fake.spaces = [space("sp1", { tabs: [{ id: "t1", active: true, name: "1" }, { id: "t2", active: false, name: "Needs you" }] })];
  fake.panes = [{ id: "p2", tab: "t2", mod: "flockbook-needs" }];
  fake.props = { overlay: "launcher" };
  const m = new Main(); m.init({}, fakeCx());
  assert.deepEqual(log.run.at(-1), ["tab.select", { id: "t2" }]);
});

test("Flockbook Needs you: the tab lists the waiting agents, asks nothing while hidden, and goes to the terminal", async () => {
  const { default: Main } = await import("../../packages/flockbook-needs/mods/flockbook-needs/main.js");
  fake.spaces = [space("sp1", { tabs: [{ id: "t1", active: true, name: "1" }, { id: "t2", active: false, name: "Needs you" }] })];
  fake.panes = [{ id: "p2", tab: "t2", mod: "flockbook-needs" }];
  fake.agents = [agent("a1", "blocked"), agent("a2", "working")];
  fake.props = { view: "needs" };
  const cx = fakeCx();
  const m = new Main(); m.init({}, cx);
  const text = textOf(m.render(cx));
  assert.match(text, /Needs you · 1/);
  assert.match(text, /Go to its terminal/);
  assert.doesNotMatch(text, /Open chat/);
  // Its tab is not the one shown: the tick asks the helper nothing.
  const before = log.exec.length;
  for (const t of cx.timers) t.f(cx);
  await cx.settle();
  assert.equal(log.exec.length, before);
  // No top bar: nothing waits on Herdr's key commands.
  assert.equal(log.run.filter(([n]) => n === "layout.select").length, 0);
});

const USAGE = "../../packages/flockbook-usage/mods/flockbook-usage/";
const jl = (...lines) => ({ code: 0, stdout: lines.map((l) => JSON.stringify(l)).join("\n") + "\n", stderr: "" });
const quotaHelper = (commands = ["quota"]) => (_c, args) => {
  const head = { type: "header", protocol: 1, sidecar: "0.1.0", cmd: args[0] }, end = { type: "end", ok: true };
  if (args[0] === "version") return jl(head, { type: "version", commands }, end);
  if (args[0] === "quota") return jl(head, { type: "quota", agent: "claude", source: "statusline", at: 1, age: 4, windows: [
    { minutes: 300, label: "5h", used: 85, left: 15, level: 20, resets_at: 1300, resets_in: "2h" },
    { minutes: 10080, label: "7d", used: 19, left: 81, level: null, resets_at: 11080, resets_in: "4d" }] }, end);
  return jl(head, end);
};
const forgetHelper = async () => (await import(`${USAGE}sidecar.js`)).forgetCommands();

test("Flockbook Usage: the palette's popup opens the Usage window, and running it again closes that window", async () => {
  const { default: Main } = await import(`${USAGE}main.js`);
  fake.props = { overlay: "launcher" };
  new Main().init({}, fakeCx());
  const opened = log.overlays.at(-1);
  assert.equal(opened.mod, "flockbook-usage");
  assert.equal(opened.props.view, "quota");
  assert.equal(opened.kind, "window");
  assert.equal(opened.key, "flockbook-usage");
  assert.equal(opened.at, undefined);
  assert.equal(opened.width, 300);
  assert.equal(opened.height, opened.props.h);
  assert.deepEqual(log.closed, ["launcher"]);
  fake.props = { overlay: "launcher2" };
  new Main().init({}, fakeCx());
  assert.equal(log.overlays.length, 1, "nothing new opened");
  assert.equal(log.closed.length, 3, "the window and both launchers closed");
});

test("Flockbook Usage: built once with no overlay (herdr-app check), it opens nothing", async () => {
  const { default: Main } = await import(`${USAGE}main.js`);
  fake.props = {};
  const m = new Main(); m.init({}, fakeCx()); m.render(fakeCx());
  assert.equal(log.overlays.length, 0);
});

test("Flockbook Usage: the window shows the bars with no Pin (no top bar), asks every minute, and grows to fit", async () => {
  await forgetHelper();
  fake.exec = quotaHelper();
  const { default: Main } = await import(`${USAGE}main.js`);
  const { cardHeight } = await import(`${USAGE}quota.js`);
  const h0 = cardHeight();
  fake.shared["flockbook.quota.card"] = "o1";
  fake.props = { view: "quota", overlay: "o1", h: h0 };
  const cx = fakeCx();
  const m = new Main(); m.init({}, cx);
  await cx.settle();
  const text = textOf(m.render(cx));
  assert.match(text, /Claude Code.*5h.*15% left.*7d.*81% left/s);
  assert.doesNotMatch(text, /Pin|Follow|Top bar/);
  assert.match(text, /×/);
  // The first reading needs another height: the window opens again under the same key, taller.
  const again = log.overlays.at(-1);
  assert.equal(again.key, "flockbook-usage");
  assert.ok(again.height > h0);
  assert.ok(cx.timers.some((t) => t.ms === 60_000), "asks every minute while open");
});

test("Flockbook Usage: with no helper the window says how to install it alone", async () => {
  await forgetHelper();
  fake.exec = () => ({ code: 127, stdout: "", stderr: "not found" });
  const { default: Main } = await import(`${USAGE}main.js`);
  fake.props = { view: "quota", overlay: "o1", h: 1 };
  const cx = fakeCx();
  const m = new Main(); m.init({}, cx);
  await cx.settle();
  assert.match(textOf(m.render(cx)), /Install the Flockbook helper.*--helper-only/);
});

const CHAT = "../../packages/flockbook-chat/mods/flockbook-chat/";

test("Flockbook Chat: from an agent's tab, the palette opens a chat tab bound to that agent, then closes itself", async () => {
  const { default: Main } = await import(`${CHAT}main.js`);
  fake.spaces = [space("sp1", { tabs: [{ id: "tb-a1", active: true, name: "api" }] })];
  fake.agents = [agent("a1", "working", { tab_name: "api" })];
  fake.props = { overlay: "launcher" };
  new Main().init({}, fakeCx());
  assert.deepEqual(log.run.at(-1), ["tab.new", { space: "sp1", name: "Chat · api", mod: "flockbook-chat", props: { view: "chat", agent: "a1" }, focus: true }]);
  assert.deepEqual(log.closed, ["launcher"]);
});

test("Flockbook Chat: that agent's chat tab already there: the palette shows it", async () => {
  const { default: Main } = await import(`${CHAT}main.js`);
  fake.spaces = [space("sp1", { tabs: [{ id: "tb-a1", active: true, name: "api" }, { id: "t9", active: false, name: "Chat · api" }] })];
  fake.panes = [{ id: "p9", tab: "t9", mod: "flockbook-chat" }];
  fake.agents = [agent("a1", "working", { tab_name: "api" })];
  fake.props = { overlay: "launcher" };
  new Main().init({}, fakeCx());
  assert.deepEqual(log.run.at(-1), ["tab.select", { id: "t9" }]);
});

test("Flockbook Chat: built once with no overlay (herdr-app check), it opens nothing", async () => {
  const { default: Main } = await import(`${CHAT}main.js`);
  fake.props = {};
  const m = new Main(); m.init({}, fakeCx()); m.render(fakeCx());
  assert.equal(log.run.filter(([n]) => n === "tab.new").length, 0);
});

test("Flockbook Chat: the tab reads its own agent (not the shown tab's), with no top bar", async () => {
  const jl = (...l) => ({ code: 0, stdout: l.map((x) => JSON.stringify(x)).join("\n") + "\n", stderr: "" });
  fake.exec = (_c, args) => args[0] === "feed"
    ? jl({ type: "header", protocol: 1, sidecar: "0.1.0", cmd: "feed" }, { type: "log", path: "/l.jsonl", agent: "claude", cursor: "c1" },
      { type: "splice", at: 0, count: 0 }, { type: "row", id: "u1", k: "user", text: "Fix the login bug" }, { type: "row", id: "a1r", k: "assistant", text: "Looking at it." }, { type: "end", ok: true })
    : jl({ type: "header", protocol: 1, sidecar: "0.1.0", cmd: args[0] }, { type: "end", ok: true });
  const { default: Main } = await import(`${CHAT}main.js`);
  fake.spaces = [space("sp1", { tabs: [{ id: "tb-a1", active: false, name: "api" }, { id: "t9", active: true, name: "Chat · api" }] })];
  fake.panes = [{ id: "p9", tab: "t9", mod: "flockbook-chat" }];
  fake.agents = [agent("a1", "working"), agent("a2", "working", { tab: "t9" })];
  fake.props = { view: "chat", agent: "a1" };
  const cx = fakeCx();
  const m = new Main(); m.init({}, cx); await cx.settle();
  const feeds = log.exec.filter(([, a]) => a[0] === "feed");
  assert.ok(feeds.length >= 1);
  assert.deepEqual(feeds[0][1].slice(0, 3), ["feed", "--terminal", "a1"]);
  assert.equal(log.run.filter(([n]) => n === "layout.select").length, 0, "no top bar");
});

test("Flockbook Chat: with no agent, the tab lists the agents; a click shows that one", async () => {
  fake.exec = () => ({ code: 0, stdout: "", stderr: "" });
  const { default: Main } = await import(`${CHAT}main.js`);
  fake.spaces = [space("sp1", { tabs: [{ id: "t9", active: true, name: "Chat" }] })];
  fake.panes = [{ id: "p9", tab: "t9", mod: "flockbook-chat" }];
  fake.agents = [agent("a1", "working", { tab_name: "api" }), agent("a2", "blocked", { tab_name: "web" })];
  fake.props = { view: "chat" };
  const cx = fakeCx();
  const m = new Main(); m.init({}, cx); await cx.settle();
  const el = m.render(cx);
  assert.match(textOf(el), /Pick an agent to read.*api.*web/s);
  byId(el, "pick-a2")._h.on_click({}, cx);
  assert.equal(m.view.address, "a2");
});
