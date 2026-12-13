<!-- Each user-visible change adds one line here, in the same branch. At release this file becomes vX.Y.Z.md. -->
## What's New in vX.Y.Z

One short line: what this release is about.

### ✨ New

- Herdr mod: the Chat and Resources screens can go into a layout of your own as single blocks (`{"mod": "flockbook", "props": {"view": "chat"}}` or `"resources"`); each has a card folder for the Herdr gallery. They follow the tab you show; Resources says when the helper is missing.
- OpenCode: read OpenCode conversations from its local SQLite database (mirrored read-only via `sqlite3` in the cache folder).

### 🔒 Security

### 🐛 Bug Fixes

### ⚙️ Changes
- Summaries: the settings now show what the Claude Code runs cost (at API prices), and the helper keeps their tokens.
