<!-- Each user-visible change adds one line here, in the same branch. At release this file becomes vX.Y.Z.md. -->
## What's New in vX.Y.Z

One short line: what this release is about.

### ✨ New

### 🔒 Security

### 🐛 Bug Fixes
- Mac app: Claude Code agents on a Linux machine connected to herdr-core show their conversation instead of "No conversation log". The app reads the start time as Claude Code writes it on Linux, with that machine's clock (#32).

### ⚙️ Changes
- Herdr mod: the chat, Needs you and the Resources badge ask the helper only while they are on screen, also in a layout that holds them in a stack of its own. A chat behind another screen no longer reads its agent's conversation every 2 s or marks it as seen.
