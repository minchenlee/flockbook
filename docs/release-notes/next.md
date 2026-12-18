<!-- Each user-visible change adds one line here, in the same branch. At release this file becomes vX.Y.Z.md. -->
## What's New in vX.Y.Z

One short line: what this release is about.

### ✨ New

- Herdr mod: the Chat and Resources screens can go into a layout of your own as single blocks (`{"mod": "flockbook", "props": {"view": "chat"}}` or `"resources"`); each has a card folder for the Herdr gallery. They follow the tab you show; Resources says when the helper is missing.
- Mac app: a tab whose agent finished while you looked at another tab gets a blue dot, in the tab bar and the Overview, until you open it.
- Mac app: Needs you shows the question an agent asks, with its options and Answer in Tab, instead of "The request text is not available".
- Mac app: the Dock icon shows how many agents wait for you.
- Mac app: a reply you typed and did not send comes back after a quit, in the same conversation (text only, kept 7 days).

### 🔒 Security

### 🐛 Bug Fixes
- Mac app: with the Herdr app closed and no herdr installed, the first screen says to open the Herdr app, not only to install herdr.
- Mac app: no notification banner or sound for the tab you are looking at.
- Mac app: a shell pane names your own shell, not always zsh.

### ⚙️ Changes
- Mac app: Needs you names each row by its tab, with the agent and workspace under it ("claude" five times said nothing).
- Mac app: Search (⌘K) also finds a tab by its agent's program ("codex") and by the name of the folder it works in.
- Summaries: the settings now show what the Claude Code runs cost (at API prices), and the helper keeps their tokens.
