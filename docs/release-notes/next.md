<!-- Each user-visible change adds one line here, in the same branch. At release this file becomes vX.Y.Z.md. -->
## What's New in vX.Y.Z

One short line: what this release is about.

### ✨ New

### 🔒 Security

### 🐛 Bug Fixes
- Mac app: Claude Code agents on a Linux machine connected to herdr-core show their conversation instead of "No conversation log". The app reads the start time as Claude Code writes it on Linux, with that machine's clock (#32).

- Two Codex agents in one folder (a parent and its children, #17): the earlier one shows its own conversation again. Codex agents that share one `codex app-server` keep no log open, and the earlier agent showed none. Agents started a few seconds apart can still show no log. When Flockbook finds no log, the chat now says so, not "No conversation yet".

### ⚙️ Changes
