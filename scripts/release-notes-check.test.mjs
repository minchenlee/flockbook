import { test } from "node:test";
import assert from "node:assert/strict";
import { check, productPaths, NOTES, SKIP_LABEL } from "./release-notes-check.mjs";

test("a product change without a release-notes line fails, and the message says what to do", () => {
  const err = check(["herdr-app/mods/flockbook/chat.js", "herdr-app/test/chat.test.mjs"]);
  assert.match(err, /herdr-app\/mods\/flockbook\/chat\.js/);
  assert.match(err, /docs\/release-notes\/next\.md/);
  assert.match(err, /no-release-note/);
  assert.doesNotMatch(err, /chat\.test\.mjs/);
});

test("the same change with a line in next.md passes", () => {
  assert.equal(check(["Sources/HerdrKit/Feed.swift", NOTES]), null);
});

test("a release PR (next.md renamed to vX.Y.Z.md: both paths listed) passes", () => {
  assert.equal(check(["Sources/HerdrDesk/App.swift", "docs/release-notes/v0.16.0.md", NOTES]), null);
});

test("a fix to an older release's notes is not a line for a product change", () => {
  assert.match(check(["Sources/HerdrDesk/App.swift", "docs/release-notes/v0.15.1.md"]), /next\.md/);
});

test("the label no-release-note lets a product change through", () => {
  assert.equal(check(["xplat/herdr-core/src/lib.rs"], ["bug", SKIP_LABEL]), null);
});

test("tests, checks, docs, CI, scripts and the gallery copies need no line", () => {
  assert.equal(check([
    "herdr-app/test/chat.test.mjs", "Sources/HerdrKitChecks/Main.swift", "Tests/HerdrKitTests/A.swift",
    "xplat/herdr-core/tests/t.rs", "xplat/flockbook-modfeed/Cargo.toml", "docs/mac-app.md", "README.md",
    ".github/workflows/ci.yml", "scripts/ui-checks.sh", "herdr-mods/flockbook-chat/mods/flockbook/chat.js",
    "herdr-app/preview.png", "web/deno.json", "xplat/herdr-core/src/question/tests.rs", "herdr-app/mods/flockbook/find.test.mjs", "xplat/spike-virt/src/main.rs", "xplat/fb-ui/src/lib.rs", "herdr-app/RECIPE.md", "site/src/lib/content.js",
  ]), null);
});

test("product paths: mod, layouts, themes, keys, installers, Mac app, shipped helper sources, phone page", () => {
  const files = [
    "herdr-app/mods/flockbook/main.js", "herdr-app/layouts/flockbook.json", "herdr-app/themes/mac-light.json",
    "herdr-app/keys.json", "herdr-app/install.sh", "Sources/HerdrDesk/A.swift", "Sources/HerdrKit/B.swift",
    "xplat/flockbook-modfeed/src/main.rs", "Sources/flockbook-notify/main.swift", "web/index.html",
  ];
  assert.deepEqual(productPaths(files), files);
});

test("a long list is cut to three paths in the message", () => {
  const err = check(["web/a.js", "web/b.js", "web/c.js", "web/d.js", "web/e.js"]);
  assert.match(err, /web\/c\.js and 2 more/);
  assert.doesNotMatch(err, /web\/d\.js/);
});
