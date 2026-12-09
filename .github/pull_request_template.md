## What and why

<!-- What does this change do, and why? -->

## Related issue

<!-- "Fixes #123", or a link to the issue or Discussion. Large changes need one first (see CONTRIBUTING.md). -->

## Checks

<!-- Tick what you ran. Paste the last line of each. -->

- [ ] `cd herdr-app && npm test` (if the Herdr app mod changed)
- [ ] `cargo test` in the crate you changed (if `xplat/` changed)
- [ ] `swift build`
- [ ] `swift run HerdrKitChecks`
- [ ] `node scripts/web-build.mjs --check` and `node scripts/web-test.mjs` (if `web/` or the phone page changed)
- [ ] `scripts/ui-checks.sh offline` (if the UI changed)
- [ ] Bug fix: a check that fails before the fix and passes after it
- [ ] A user-visible change: one line in `docs/release-notes/next.md` (else the label `no-release-note`)

## Screenshots

<!-- UI changes: light mode and dark mode. -->

## AI tools

<!-- One line: which AI tools you used, if any, for example "Claude Code wrote the first draft; I reviewed and edited it." Or "None." -->
