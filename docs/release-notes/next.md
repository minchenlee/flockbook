<!-- Each user-visible change adds one line here, in the same branch. At release this file becomes vX.Y.Z.md. -->
## What's New in vX.Y.Z

One short line: what this release is about.

### ✨ New

- Mac app: a tab whose agent finished while you looked at another tab gets a blue dot, in the tab bar and the Overview, until you open it.
- Mac app: Needs you shows the question an agent asks, with its options and Answer in Tab, instead of "The request text is not available".
- Mac app: the Dock icon shows how many agents wait for you.
- Mac app: a reply you typed and did not send comes back after a quit, in the same conversation (text only, kept 7 days).
- Herdr mod: `flockbook-modfeed uninstall` removes Flockbook (add `--dry-run` to see what it removes); `install --backup` moves your files that are in the way aside instead of stopping.
- PR status (Herdr mod and Flockbook for Mac): in Resources, each pull request shows its checks, its review state and the review comments not resolved. Click the line for the details; "Hand to agent" puts what is wrong in the reply box and sends nothing. It asks your own gh (GitHub's command line tool); no token is stored. Turn it off in the settings.
- History (Herdr mod and Flockbook for Mac): a new screen beside Needs you and Overview (⌘⇧H) lists the Claude Code and Codex conversations kept on your computer, by day, with search and "this folder". Pick one to read its last messages (the agent's replies drawn as Markdown: headings, lists, code, tables), resume it in a new tab, fork it (Claude Code) or copy its ID. Turn it off in the settings.
- Command palette (Herdr mod and Flockbook for Mac): ⌘K opens a dialog over the window to jump to a tab of any workspace, a workspace, a pull request or file the agent pointed to, or a Flockbook command. Type a few letters, Enter goes. Turn it off in the settings.
- Usage (Herdr mod and Flockbook for Mac): two rings in the top bar and a row on the Overview show what is left of your Claude Code and Codex limits (outer ring: the week; inner: five hours; orange under 20%), with a notice at 20%, 10% and 5%. Only the numbers the provider reports, read on your computer; nothing is estimated or sent. Claude Code reports its limits through Flockbook's status line (Flockbook for Mac: Settings, Agents, Status line; Herdr mod without the Mac app: Turn on in the usage card). Click the rings for a card with every account and each model's own limit, and pin the account the top bar shows. Turn Usage off in the settings.
- History (Herdr mod and Flockbook for Mac): a search opens the conversation at the message that has your words, marked, with "1 of 3" and arrows to the next one (Jump to end goes back to its end). The list shows each agent's mark, the project and branch, and the found words marked; runs no one sat at (claude -p, codex exec) fold into one row per day; pin a conversation to keep it on top; "Show 200 older" goes further back; choose one agent. The header says the branch, how long it went on, how many messages, and how many files it changed and commands it ran. ↑↓ pick, Enter resumes (or goes to the open tab), ⌘Enter forks, Esc clears the search and then goes back. A long search says how many logs it has read and can be stopped.
- Herdr mod: History searches the messages too, not only titles, and a conversation already open in a tab shows "Go to tab" instead of Resume. ⌘K finds a pull request by "#12", its repository, "pr" or "pull request". In Resources, a pull request's status words wrap instead of being cut off, and a failing check opens its CI page.
- Flockbook Resources, a mod of its own in the Herdr gallery: the Resources window in any layout, from the command palette ("Flockbook: Resources"). `install.sh -s -- --helper-only` installs the helper it needs without the Flockbook layout.
- Flockbook Needs you, a mod of its own in the Herdr gallery: from the command palette ("Flockbook: Needs you"), a tab in any layout lists every agent that waits for you, with its approval or question, answered from there.
- Flockbook Usage, a mod of its own in the Herdr gallery: from the command palette ("Flockbook: Usage"), a small window in any layout shows how much of each Claude Code and Codex limit is left, as the provider reports it, with a notice at 20, 10 and 5% left.
- Flockbook Chat, a mod of its own in the Herdr gallery: from the command palette ("Flockbook: Chat"), an agent's conversation as a chat in a tab of its own, in any layout, with the reply box and the approval cards.

### 🔒 Security

### 🐛 Bug Fixes
- Mac app: with the Herdr app closed and no herdr installed, the first screen says to open the Herdr app, not only to install herdr.
- Mac app: no notification banner or sound for the tab you are looking at.
- Mac app: a shell pane names your own shell, not always zsh.
- Flockbook for Mac: ⌘K takes your typing as soon as it opens, also from a terminal pane, and holding Up or Down keeps moving through the list.
- Herdr mod: the + button in the reply box opens the file dialog again, in front of the Herdr window (#60, #61).
- History (Herdr mod and Flockbook for Mac): searching what was said is fast with many or large conversation logs, and the Mac app shows what it found while it is still looking.
- History (Herdr mod and Flockbook for Mac): titles and found lines no longer show `&lt;`, `**` or list dashes, and "This folder" says which folder.
- Usage (Herdr mod and Flockbook for Mac): Codex's limits no longer disappear after a few newer Codex sessions that have no reading of their own (a short `codex exec`, a session closed before its first answer).

### ⚙️ Changes
- Mac app: Needs you names each row by its tab, with the agent and workspace under it ("claude" five times said nothing).
- Mac app: Search also finds a tab by its agent's program ("codex") and by the name of the folder it works in.
- Herdr mod: the install ends with what to do next; when the chat cannot load, it shows the install command to copy, Try again, Open terminal and Copy details; `flockbook-modfeed --help` and `--version` print plain text.
- Summaries: the settings now show what the Claude Code runs cost (at API prices), and the helper keeps their tokens.
