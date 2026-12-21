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
import { textOf } from "./stub/ui.mjs";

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
