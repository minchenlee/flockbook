// The Herdr gallery cards under herdr-mods/ (Chat and Resources): each is a Mods card (RECIPE.md with a short
// first paragraph, a 1600 × 1000 preview.png, mods/flockbook/mod.json, no layouts/), and each card's copy of the mod
// is the mod as it is in herdr-app/mods/flockbook, file for file (the files the install puts in a home). A copy
// that differs fails here: run scripts/sync-gallery-mods.sh and commit the copies.
import { test } from "node:test";
import assert from "node:assert/strict";
import { readdirSync, statSync, readFileSync, existsSync } from "node:fs";
import { join, dirname } from "node:path";
import { fileURLToPath } from "node:url";
import { installed } from "../../scripts/known-files.mjs";

const repo = join(dirname(fileURLToPath(import.meta.url)), "../..");
const cards = ["flockbook-chat", "flockbook-resources"];
const walk = (dir, base = dir) => !existsSync(dir) ? [] : readdirSync(dir).flatMap((n) => {
  const p = join(dir, n);
  return statSync(p).isDirectory() ? walk(p, base) : [p.slice(base.length + 1)];
});
const files = (root) => walk(join(root, "mods/flockbook")).map((f) => `mods/flockbook/${f}`).filter(installed).sort();

test("the gallery holds exactly the Chat and Resources cards", () => {
  const dirs = readdirSync(join(repo, "herdr-mods")).filter((d) => statSync(join(repo, "herdr-mods", d)).isDirectory()).sort();
  assert.deepEqual(dirs, cards);
});

for (const card of cards) {
  const dir = join(repo, "herdr-mods", card);

  test(`${card}: its mods/flockbook is the mod as it is (run scripts/sync-gallery-mods.sh)`, () => {
    const src = files(join(repo, "herdr-app")), copy = files(dir);
    assert.ok(src.length > 10, "the mod's files");
    const missing = src.filter((f) => !copy.includes(f));
    const extra = copy.filter((f) => !src.includes(f));
    const differ = src.filter((f) => copy.includes(f) && !readFileSync(join(repo, "herdr-app", f)).equals(readFileSync(join(dir, f))));
    assert.deepEqual({ missing, extra, differ }, { missing: [], extra: [], differ: [] });
  });

  test(`${card}: a Mods card (RECIPE.md first paragraph at most 500 characters, 1600 × 1000 preview, mod.json, no layouts/)`, () => {
    const recipe = readFileSync(join(dir, "RECIPE.md"), "utf8");
    const parts = recipe.split(/\n\s*\n/);
    assert.match(parts[0], /^# \S/, "a title");
    assert.ok(parts[1].length <= 500, `first paragraph ${parts[1].length} characters`);
    assert.match(recipe, /!\[[^\]]+\]\(preview\.png\)/);
    assert.deepEqual(recipe.match(/^## .*$/gm), ["## What you see", "## How it behaves", "## Built from", "## Watch out", "## Done when"], "Herdr's sections, in order, and no others");
    const view = card.replace("flockbook-", "");
    assert.ok(recipe.includes(`"view": "${view}"`), "the block it adds");
    const png = readFileSync(join(dir, "preview.png"));
    assert.equal(png.toString("latin1", 12, 16), "IHDR");
    assert.deepEqual([png.readUInt32BE(16), png.readUInt32BE(20)], [1600, 1000]);
    assert.equal(JSON.parse(readFileSync(join(dir, "mods/flockbook/mod.json"), "utf8")).name ?? "flockbook", "flockbook");
    assert.equal(existsSync(join(dir, "layouts")), false);
    if (existsSync(join(dir, "keys.json"))) JSON.parse(readFileSync(join(dir, "keys.json"), "utf8"));
  });
}

test("the release zip and the helper's install take herdr-app only, not the gallery copies", () => {
  const pkg = readFileSync(join(repo, "scripts/package-mod.sh"), "utf8");
  const build = readFileSync(join(repo, "xplat/flockbook-modfeed/build.rs"), "utf8");
  assert.doesNotMatch(pkg, /herdr-mods/);
  assert.doesNotMatch(build, /herdr-mods/);
  assert.match(pkg, /cp -R herdr-app\/layouts herdr-app\/mods herdr-app\/themes/);
});
