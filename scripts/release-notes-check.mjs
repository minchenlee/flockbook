// A pull request that changes what a person sees or runs adds one line to docs/release-notes/next.md (CONTRIBUTING.md,
// "Each user-visible change adds one line"). CI runs this on every pull request (ci.yml, job notes).
// Input: the changed paths (old and new path of a moved file), one per line, on stdin; env LABELS = the PR's labels,
// comma-separated. Exit 1 with a message that says what to do; exit 0 when the PR adds a line or needs none.
import { readFileSync } from "node:fs";
import { pathToFileURL } from "node:url";

export const NOTES = "docs/release-notes/next.md";
export const SKIP_LABEL = "no-release-note";

// Code a person sees or runs: the mod, its layouts, themes and keys, the Mac app, the helpers that ship, the phone
// page. Tests, checks, docs, CI and the gallery copies under herdr-mods/ (synced from herdr-app/mods) are not.
const PRODUCT = [
  /^herdr-app\/(mods|layouts|themes)\//,
  /^herdr-app\/keys\.json$/,
  /^herdr-app\/install(-isolated)?\.sh$/,
  /^Sources\/(HerdrDesk|HerdrKit|flockbook-notify|flockbook-statusline)\//,
  /^xplat\/(flockbook-modfeed|herdr-core)\/src\//,
  /^web\//,
];

// Test files kept beside the code (Rust `tests.rs` modules, `*.test.mjs`) and the phone page's type-check config are
// not product.
const NOT_PRODUCT = [/^web\/deno\.json$/, /(^|\/)tests?\.rs$/, /\/tests?\//, /\.test\.m?js$/];

export function productPaths(files) {
  return [...new Set(files.filter((f) => PRODUCT.some((re) => re.test(f)) && !NOT_PRODUCT.some((re) => re.test(f))))];
}

// Returns null when the PR is fine, else the error message.
export function check(files, labels = []) {
  if (labels.includes(SKIP_LABEL)) return null;
  // A release PR renames next.md to vX.Y.Z.md: the old path is in the list, so it passes here too. A fix to an older
  // vX.Y.Z.md is not a line for this change.
  if (files.includes(NOTES)) return null;
  const hit = productPaths(files);
  if (hit.length === 0) return null;
  const shown = hit.slice(0, 3).join(", ") + (hit.length > 3 ? ` and ${hit.length - 3} more` : "");
  return `release-notes: this PR changes ${shown} (code a person sees or runs) but not ${NOTES}. ` +
    `Add one line under its section (New, Security, Bug Fixes or Changes), in plain words, as a user would say it. ` +
    `If nobody can see this change (a refactor, tests, CI), add the label ${SKIP_LABEL} to the PR.`;
}

if (import.meta.url === pathToFileURL(process.argv[1] ?? "").href) {
  const files = readFileSync(0, "utf8").split("\n").map((s) => s.trim()).filter(Boolean);
  const labels = (process.env.LABELS ?? "").split(",").map((s) => s.trim()).filter(Boolean);
  const err = check(files, labels);
  if (err) {
    console.log(`::error title=Release notes::${err}`);
    process.exit(1);
  }
  console.log(`release-notes: ok (${files.length} files, ${productPaths(files).length} product paths)`);
}
