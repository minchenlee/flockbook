#!/usr/bin/env bash
# Copies the mod (herdr-app/mods/flockbook) into each Herdr gallery card under herdr-mods/: the Chat and
# Resources cards each hold their own copy of mods/flockbook/, because the gallery copies a card's folder as it is.
# The same files as the install puts in a home (scripts/known-files.mjs installed()). A file in a copy that the
# mod no longer has is removed. herdr-app/test/gallery-mods.test.mjs fails while a copy differs: run this after
# a change to the mod, and commit the copies with it.
#   scripts/sync-gallery-mods.sh
set -euo pipefail
cd "$(dirname "$0")/.."
exec node --input-type=module -e '
import { installed } from "./scripts/known-files.mjs";
import { readdirSync, statSync, mkdirSync, copyFileSync, readFileSync, rmSync, existsSync } from "node:fs";
import { join, dirname } from "node:path";
const walk = (dir, base = dir) => !existsSync(dir) ? [] : readdirSync(dir).flatMap((n) => {
  const p = join(dir, n);
  return statSync(p).isDirectory() ? walk(p, base) : [p.slice(base.length + 1)];
});
const mine = (root) => walk(join(root, "mods/flockbook")).map((f) => "mods/flockbook/" + f).filter(installed);
const src = mine("herdr-app");
if (!src.includes("mods/flockbook/mod.json")) { console.error("herdr-app/mods/flockbook/mod.json is missing: nothing synced"); process.exit(1); }
for (const card of readdirSync("herdr-mods").map((c) => join("herdr-mods", c)).filter((c) => statSync(c).isDirectory())) {
  let n = 0;
  for (const f of src) {
    const from = join("herdr-app", f), to = join(card, f);
    if (existsSync(to) && readFileSync(to).equals(readFileSync(from))) continue;
    mkdirSync(dirname(to), { recursive: true }); copyFileSync(from, to); n++;
  }
  const keep = new Set(src);
  for (const f of walk(join(card, "mods/flockbook")).map((f) => "mods/flockbook/" + f)) {
    if (!keep.has(f)) { rmSync(join(card, f)); n++; }
  }
  console.log(card + ": " + n + " file(s) changed");
}
'
