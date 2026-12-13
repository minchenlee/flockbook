<!-- Each user-visible change adds one line here, in the same branch. At release this file becomes vX.Y.Z.md. -->
## What's New in vX.Y.Z

One short line: what this release is about.

### ✨ New

- Herdr app mod: tabs running GitHub Copilot CLI (`copilot`) show their conversation: your messages, its replies and its tool calls. Needs the Flockbook helper of this release; Flockbook for Mac does not know `copilot` yet.
- Herdr mod: the Chat and Resources screens can go into a layout of your own as single blocks (`{"mod": "flockbook", "props": {"view": "chat"}}` or `"resources"`); each has a card folder for the Herdr gallery. They follow the tab you show; Resources says when the helper is missing.

### 🔒 Security

### 🐛 Bug Fixes

### ⚙️ Changes
- Summaries: the settings now show what the Claude Code runs cost (at API prices), and the helper keeps their tokens.
