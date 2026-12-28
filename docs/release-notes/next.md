<!-- Each user-visible change adds one line here, in the same branch. At release this file becomes vX.Y.Z.md. -->
## What's New in vX.Y.Z

One short line: what this release is about.

### ✨ New

- Windows: a one-line install for Flockbook for the Herdr app, `powershell -c "irm https://github.com/minchenlee/flockbook/releases/latest/download/install.ps1 | iex"`.
- In the Herdr app, open Flockbook settings and choose Sidebar to fit more workspaces, expand their agent lists, or highlight spaces where agents are working.

### 🔒 Security

### 🐛 Bug Fixes
- The green check is a notification in the Herdr app and on the phone page: it goes when you open that chat, or when the agent finishes while you look at it, and comes back at the next finish. One look clears it on every machine.
- On Windows a resumed Codex pane checks which recent log it has open, so it no longer picks a newer conversation just because it shares the folder.

- Herdr mod: `flockbook-modfeed uninstall --home <another home>` (a test home, say) no longer turns off the phone page or deletes `~/.flockbook/serve/` when they belong to your usual home.
- Flockbook for the Herdr app now shows commands you entered with Claude Code’s `!` shortcut in chat history.
- Chat (Herdr app and Mac app, Claude Code): a message is no longer joined to a half-typed draft in the terminal. The send is held back with "The agent's box has text in it" and the draft stays, also with prompt suggestions on (Claude Code's default). A dim suggestion still does not stop a send. On the Mac this needs a terminal on the hc backend; in herdr's own terminals a draft that does not start with "/" is still joined while prompt suggestions are on. (#79)
- Herdr mod and Flockbook for Mac: questions from newer Claude Code versions (tried on 2.1.330, 2.1.354 and 2.1.358) can be answered from the card again. Before, the card said "the question is not on screen", or stopped at the last step.
- In Herdr Desktop, widening a zoomed window keeps the chat column centered and prevents messages from wrapping sooner.
- omp: a chat resumed after its folder moved, or with an advisor or subagents running, shows its own conversation, not another one from that folder.

### ⚙️ Changes
