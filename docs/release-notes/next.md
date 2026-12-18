<!-- Each user-visible change adds one line here, in the same branch. At release this file becomes vX.Y.Z.md. -->
## What's New in vX.Y.Z

One short line: what this release is about.

### ✨ New

- Herdr mod: the Chat and Resources screens can go into a layout of your own as single blocks (`{"mod": "flockbook", "props": {"view": "chat"}}` or `"resources"`); each has a card folder for the Herdr gallery. They follow the tab you show; Resources says when the helper is missing.
- Herdr mod: `flockbook-modfeed uninstall` removes Flockbook (add `--dry-run` to see what it removes); `install --backup` moves your files that are in the way aside instead of stopping.

### 🔒 Security

### 🐛 Bug Fixes
- Herdr mod: the + button in the reply box opens the file dialog again, in front of the Herdr window (#60, #61).

### ⚙️ Changes
- Herdr mod: the install ends with what to do next; when the chat cannot load, it shows the install command to copy, Try again, Open terminal and Copy details; `flockbook-modfeed --help` and `--version` print plain text.
- Summaries: the settings now show what the Claude Code runs cost (at API prices), and the helper keeps their tokens.
