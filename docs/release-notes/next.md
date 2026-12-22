<!-- Each user-visible change adds one line here, in the same branch. At release this file becomes vX.Y.Z.md. -->
## What's New in vX.Y.Z

One short line: what this release is about.

### ✨ New

### 🔒 Security

### 🐛 Bug Fixes

- Herdr mod and phone page: scrolling up in a long conversation no longer shows old tool calls as "Wants to …" with a spinner, without their result, or a turn's footer in the middle of the turn.
- History (Herdr mod and Flockbook for Mac): search ignores case in every alphabet ("Привет", "Élan", "İzmir"); before, a word with a capital letter outside A–Z was not found, not even typed as it stands.
- History (Herdr mod): a name given with /rename no longer goes missing on some long conversations in Chinese, Japanese or other non-English text.

### ⚙️ Changes

- History (Herdr mod): the list opens about 6 times faster and a search of every conversation is 2 to 6 times faster (measured on 1,000 logs, 0.9 GB).
