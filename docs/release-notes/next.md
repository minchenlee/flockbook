<!-- Each user-visible change adds one line here, in the same branch. At release this file becomes vX.Y.Z.md. -->
## What's New in vX.Y.Z

One short line: what this release is about.

### ✨ New

- Windows: a one-line install for Flockbook for the Herdr app, `powershell -c "irm https://github.com/minchenlee/flockbook/releases/latest/download/install.ps1 | iex"`.
- In the Herdr app, open Flockbook settings and choose Sidebar to fit more workspaces, expand their agent lists, or highlight spaces where agents are working.

### 🔒 Security

### 🐛 Bug Fixes
- Chat (Mac app and Herdr app, Codex): while Codex shows a menu in its terminal, such as the one near the usage limit, a message is not sent into it and the note says to answer the menu first.
- Chat (Mac app and Herdr app, Codex): after `/clear` the chat follows the new conversation. Before, it stayed on the old one or went empty. With several Codex agents in one folder each chat finds its own conversation by the terminal's title. Codex agents on another machine are not covered yet.
- Mac app: a message sent while the one before is still going out, for example right after Codex's `/clear`, waits its turn. Before, it came back unsent with a note about a pull.
- Chat (Mac app, Herdr app and phone page, Codex 0.180): a message sent right after a session starts is no longer refused because of Codex's moving dots over the empty box; it waits until Codex is ready. `/clear` is no longer shown as failed.
- Chat (Herdr app and phone page, Claude Code): you can send a message while something is typed in the agent's terminal. The text there is set aside (Claude Code's Ctrl+S), your message goes alone, and the text comes back. Before, the send was refused, or it hung and could go out joined to that text. When Claude Code already keeps one text aside and has another in its box, nothing is sent and the chat says why. This also works in a wide terminal, where Claude Code draws its companion beside the box.
- In the Herdr app, a chat on another machine that is slow to answer no longer keeps every other chat on the loading screen. Going to another layout and back shows a chat's messages at once.
- The green check is a notification in the Herdr app and on the phone page: it goes when you open that chat, or when the agent finishes while you look at it, and comes back at the next finish. One look clears it on every machine. A window that opens behind another app does not clear it.
- Chat (Herdr app and phone page, Codex): a long message no longer stays unsent in the terminal while the chat says it was sent, also while Codex works. When Codex takes the Enter as a line break, Flockbook presses Enter once more; if Codex still does not start, the chat says so and keeps your text.
- On Windows a resumed Codex pane checks which recent log it has open, so it no longer picks a newer conversation just because it shares the folder.
- Phone page (Herdr app): a chat that cannot be read says why, for example that the helper does not run on that machine. Before, it said "Loading…" for good.

- Herdr app: the first time Flockbook runs, it knows whether the sidebar was left open, so the sidebar button works on the first click.
- Herdr mod: `flockbook-modfeed uninstall --home <another home>` (a test home, say) no longer turns off the phone page or deletes `~/.flockbook/serve/` when they belong to your usual home.
- Herdr app sidebar: a space's initials are the same as in the Mac app and on the phone page. "Studio – North" shows SN, not "S–".
- Flockbook for the Herdr app now shows commands you entered with Claude Code’s `!` shortcut in chat history.
- Chat (Herdr app): scrolling up in a long reply stays where you are when the agent writes more or older messages load, and a long reply no longer jumps up and down while it is written.
- Chat (Mac app and its phone page, Claude Code): the same as in the Herdr app: a message goes out while something is typed in the agent's terminal. The text there is set aside, your message goes alone, and the text comes back. This needs a terminal on the hc backend.
- The green check in the Mac app means "finished and not looked at yet", as in Herdr: it goes when you look at that chat in the Mac app, on its phone page or in Herdr, and comes back at the next finish. This needs a terminal on the hc backend.
- Chat (Mac app, Claude Code): a message is no longer joined to a half-typed draft in the terminal. A dim prompt suggestion does not count as a draft. In herdr's own terminals (not hc) the send is held back with "The agent's box has text in it"; there a draft that does not start with "/" is still joined while prompt suggestions are on (Claude Code's default). (#79)
- Herdr mod and Flockbook for Mac: questions from newer Claude Code versions (tried on 2.1.330, 2.1.354 and 2.1.358) can be answered from the card again. Before, the card said "the question is not on screen", or stopped at the last step.
- In Herdr Desktop, widening a zoomed window keeps the chat column centered and prevents messages from wrapping sooner.
- Chat (Herdr app): no more large empty space under messages when Herdr is zoomed in, or under a message with a long link. Zoomed out, the last lines are no longer cut off.
- omp: a chat resumed after its folder moved, or with an advisor or subagents running, shows its own conversation, not another one from that folder.
- Chat (Herdr app, phone page and Mac app, Claude Code 2.1.358): a message sent while Claude works shows as queued again. Before, it left the chat after 20 seconds although Claude still had it.
- Herdr app: the first click on Needs you, Overview or History after a start no longer jumps back to the chat.
- Herdr app: Rename… on a chat changes its name in the sidebar's agent list too, also when its terminal was started with a name of its own.

### ⚙️ Changes
