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
