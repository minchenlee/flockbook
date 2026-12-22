<!-- Each user-visible change adds one line here, in the same branch. At release this file becomes vX.Y.Z.md. -->
## What's New in vX.Y.Z

One short line: what this release is about.

### ✨ New

- Herdr app mod: the top bar says how many agents wait for you in any workspace, and ⌘J goes to the next one (then to the ones that are done).
- Herdr app mod: Stop (⌘.) beside Send stops the turn of a working Claude Code, Codex, pi or omp agent.
- Herdr app mod: a message you send shows under the chat at once, and says when it waits in the agent's queue.
- Herdr app mod: ↑ in an empty reply box brings back what you sent before.
- Flockbook Resources, a mod of its own (`packages/flockbook-resources`): the Resources window in any layout, from the command palette ("Flockbook: Resources"). `install.sh -s -- --helper-only` installs the helper it needs without the Flockbook layout.
- Flockbook Needs you, a mod of its own (`packages/flockbook-needs`): from the command palette ("Flockbook: Needs you"), a tab in any layout lists every agent that waits for you, with its approval or question, answered from there.
- Flockbook Usage, a mod of its own (`packages/flockbook-usage`): from the command palette ("Flockbook: Usage"), a small window in any layout shows how much of each Claude Code and Codex limit is left, as the provider reports it, with a notice at 20, 10 and 5% left.
- Flockbook Chat, a mod of its own (`packages/flockbook-chat`): from the command palette ("Flockbook: Chat"), an agent's conversation as a chat in a tab of its own, in any layout, with the reply box and the approval cards.

### 🔒 Security

### 🐛 Bug Fixes

- Herdr mod and phone page: scrolling up in a long conversation no longer shows old tool calls as "Wants to …" with a spinner, without their result, or a turn's footer in the middle of the turn.
- History (Herdr mod and Flockbook for Mac): search ignores case in every alphabet ("Привет", "Élan", "İzmir"); before, a word with a capital letter outside A–Z was not found, not even typed as it stands.
- History (Herdr mod): a name given with /rename no longer goes missing on some long conversations in Chinese, Japanese or other non-English text.
- Herdr app mod: text you typed and did not send is still there after a restart, in the same conversation.
- Herdr app mod: Needs you takes the keyboard when it opens (↑ ↓, 1-9, Enter), and stays on the agent you are at when another one starts to wait.
- Herdr app mod: back on the chat from another screen, you can type or answer at once.
- Mac app: phone access over your own network could fail to turn on, and stay that way, for about 1 Mac in 256 because of the certificate it made. A new certificate is made instead.

### ⚙️ Changes

- History (Herdr mod): an index of your conversations, made in the background, makes the list 19 to 64 times and a search 8 to 116 times faster (measured on 1,000 logs, 0.9 GB). It is one file, `flockbook/history.idx`, without the text of your messages; turning History off removes it.
- History and Find in chat (Herdr mod): the History list is read as soon as it is shown, and a search starts sooner after you stop typing.
- Find in chat (Herdr mod): after the first search in a conversation, the next ones are 17 to 57 times faster (measured on a 60 MB log).
- Herdr app mod: ⌘K lists the tabs that wait for you first, then the ones you had open last, so ⌘K Enter goes back to the tab before.
- Herdr app mod: a cleaner look on every screen. One set of buttons, keycaps and state marks; Overview puts what waits and what works in cards and the rest in quiet lines; approval and question cards, Needs you, Settings, the ⌘K palette and the empty screens are redrawn. The sidebar shows the three tabs that matter most, so one that waits for you is never behind the "+N".
- Mac app: in the ⌘K palette and Search, each command has its own symbol and its keys show as keycaps; the palette has a line of key hints at its foot. Overview says how many tabs each section holds, leaves out zero counts, and lines the names up from card to card.
