# Flockbook for Mac

A native macOS app that shows your Herdr agents' conversations in a layout that is easier to read than the terminal.

**[Download for macOS](https://github.com/minchenlee/flockbook/releases/tag/v0.16.0)** · [Website](https://flockbook.mclee.dev) · Requires macOS 15 or later. Back to the [README](../README.md).

## Features

The screenshots use a fictional demo session (`scripts/demo-seed.sh`).

### Sidebar and overview

The sidebar lists your Herdr workspaces. Overview shows every tab and its state: working, waiting for you, done or idle.

<picture>
  <source media="(prefers-color-scheme: dark)" srcset="media/overview-dark.png">
  <img src="media/overview-light.png" alt="Sidebar and overview" width="800">
</picture>

### Conversation view

Each agent's session log is shown as a document: Markdown, code, tables, and tool calls folded into short chips.

<picture>
  <source media="(prefers-color-scheme: dark)" srcset="media/conversation-dark.png">
  <img src="media/conversation-light.png" alt="Conversation view" width="800">
</picture>

### Reply

Type under the conversation and press Return to send. You can paste images or attach a file path.

<picture>
  <source media="(prefers-color-scheme: dark)" srcset="media/reply-dark.png">
  <img src="media/reply-light.png" alt="Reply" width="800">
</picture>

### Pictures

Screenshots you paste and pictures the agent reads (for example a simulator screenshot) show in the conversation. Click one to see it at full size.

<picture>
  <source media="(prefers-color-scheme: dark)" srcset="media/pictures-dark.png">
  <img src="media/pictures-light.png" alt="Pictures in the conversation" width="800">
</picture>

### Queued messages

Messages you send while an agent works wait in the agent's queue. Flockbook shows them above the reply field, on the Mac and on the phone, until the agent takes them. For Claude Code, **Pull back to edit** moves the queue into the reply field; Codex's queue is edited in its terminal.

<picture>
  <source media="(prefers-color-scheme: dark)" srcset="media/queued-dark.png">
  <img src="media/queued-light.png" alt="Two queued messages above the reply field, with Pull back to edit" width="800">
</picture>

### Question card

When an agent asks a question with options, pick an answer from a card.

<picture>
  <source media="(prefers-color-scheme: dark)" srcset="media/question-dark.png">
  <img src="media/question-light.png" alt="Question card" width="800">
</picture>

### Approval card

When an agent asks for permission, choose Allow or Deny without opening the terminal.
The "needs you" notification shows the command and has the same buttons; on macOS they are under **Options** when you hover over the notification.

<picture>
  <source media="(prefers-color-scheme: dark)" srcset="media/approval-dark.png">
  <img src="media/approval-light.png" alt="Approval card" width="800">
</picture>

### Needs you

Agents that wait for you are collected in one list, marked in orange (⇧⌘I). Each row is named by its tab, with the agent and workspace under it. Select one to see what it waits on: an approval card you can answer there, or the question it asks with its options and **Answer in Tab**. The Dock icon shows how many agents wait.

A tab whose agent finished while you looked at another tab gets a blue dot, in the tab bar and the Overview, until you open it.

<picture>
  <source media="(prefers-color-scheme: dark)" srcset="media/needs-you-dark.png">
  <img src="media/needs-you-light.png" alt="Needs you" width="800">
</picture>

### Split panes

A tab with split panes shows one conversation per pane, stacked.

<picture>
  <source media="(prefers-color-scheme: dark)" srcset="media/split-dark.png">
  <img src="media/split-light.png" alt="Split panes" width="800">
</picture>

### Embedded terminal

Press Control-backtick (⌃`) to see the real terminal of the pane in a sheet.

<picture>
  <source media="(prefers-color-scheme: dark)" srcset="media/terminal-dark.png">
  <img src="media/terminal-light.png" alt="Embedded terminal" width="800">
</picture>

### Since you left and Summaries

Back on a chat after 5 minutes or more, a card says how long you were away, how many messages came, and what the log shows (for example "Edited 5 files · tests passed"). Turn on **Summaries** in Settings > General > What agents did (off by default), and for Claude Code, Codex and pi agents a model adds two lines: the state of the work, and what it needs from you. The README's [Privacy](../README.md#privacy) section says what is sent to the model.

### Resources

⇧⌘R, or the toolbar button with a badge of new items, opens a panel right of the chat with the docs, artifacts, PRs, commands and links the session touched. **Show in chat** jumps to the message.

### Find and Search

⌘F finds a word in the whole chat: ↑ / Return / ⌘G go to the older match, ↓ / ⇧Return / ⇧⌘G to the newer, Esc goes back. ⌘K searches every tab by its name, its workspace, its agent's name or program, and the name of the folder it works in; Return opens the selected one.

### Notifications

When an agent starts to wait for you, macOS shows a notification with its tab and workspace; for a permission prompt it has **Allow** and **Deny** under **Options**. There is none for the tab you are looking at. Turn them off or change their sound in System Settings > Notifications > Flockbook.

### Keyboard shortcuts

⌘/ lists every shortcut, with a search field. A few to start: ⌘T new tab, ⌘1–⌘9 go to a tab, ⌃Tab next tab, ⌥⌘↑ / ⌥⌘↓ workspaces, ⌘B sidebar, ⇧⌘\ Overview, ⇧⌘I Needs you, ⌃` terminal.

### Remote access (phone)

Read your agents, and Allow or answer, from your phone. Off by default. Tailscale keeps the page private to your own devices.

1. Install [Tailscale](https://tailscale.com/download) on the Mac and on the phone. Sign in with the same account on both.
2. In the [Tailscale admin console](https://login.tailscale.com/admin/dns), on the DNS page, turn on **MagicDNS** and **HTTPS Certificates**.
3. In Flockbook, open **Settings > Remote**, turn on **Remote access**. The checklist shows each step with a tick.
4. Click **Turn On** at "Tailscale Serve". It runs the command it shows (or copy it and run it yourself). It shares only port 7480 with your tailnet, never the internet, and leaves your other Serve settings alone. **Turn Off** removes only that port.
5. Click **Pair a Device** and scan the QR code with the phone. A paired phone can read; turn on input for it in **Devices**.

A phone with input can also send images: tap **+** in the message box (camera or photos, up to 4, 10 MB each). The Mac re-encodes each image (no location or camera data is kept) and stores it in Flockbook's cache folder.

Codex questions can be answered from the phone. Claude Code questions need one more step: at **Answer Claude questions from the phone**, click **Install…**. The sheet shows the exact entry it adds to `~/.claude/settings.json` (a copy of the file is kept first). The hook only tells Flockbook the question; the phone answers only when the picker on screen matches it exactly, else it says to answer on the Mac. Restart running Claude sessions to include them. **Uninstall…** removes only that entry.

<picture>
  <source media="(prefers-color-scheme: dark)" srcset="media/phone-dark.png">
  <img src="media/phone-light.png" alt="Flockbook on a phone" width="800">
</picture>

#### Notifications on the phone

Tap **Notify me** at the top of the agent list. The phone then shows a notification when an agent needs you, also when the page is closed. On iPhone, add Flockbook to the Home Screen first and turn on notifications there. The notification has the agent's title, workspace and tab, never conversation text. It goes through your phone's push service (Apple, Google, Mozilla or Microsoft).

<picture>
  <source media="(prefers-color-scheme: dark)" srcset="media/push-dark.png">
  <img src="media/push-light.png" alt="Notifications on the phone" width="800">
</picture>

**Direct address** (no Tailscale Serve) is under the same setting, marked advanced and less safe: it uses a self-signed certificate that the phone's browser cannot check.

### Herdr app terminals (herdr-core)

Terminals of the official Herdr app (herdr-core) show beside the herdr server's, grouped by the app's spaces and tabs. They get the same conversation view, approval and question cards, and scrollback.

## Requirements

- macOS 15 or later
- Herdr, running
- Agents in Herdr: Claude Code, Codex, Grok Build, Cursor, pi, or Antigravity CLI (agy). Flockbook reads their local session logs to show the conversation.

## Releases

Download the latest `Flockbook-<version>.dmg` or `.zip` from GitHub Releases. Builds are universal (Apple silicon and Intel). Check the download against `SHA256SUMS`.

Release notes say whether a build is signed and notarized. An unsigned build is blocked by macOS on first open; to run it anyway:

```sh
xattr -dr com.apple.quarantine /Applications/Flockbook.app
```

Signed builds update themselves: once an hour Flockbook checks for a new release, and it installs one only after you agree (Sparkle; turn the check off in Settings, or use Flockbook > Check for Updates…). Versions up to 0.1.2 have no updater: install the next release by hand once.

## Uninstall

Before you delete the app, undo what it changed outside its own folders:

1. **Settings > Agents**: switch off **Show Claude Code status line** and **Show Grok Build status line** if they are on. They put your own status line back. If you skip this, Claude Code and Grok keep running a program inside the deleted app, and their status line stays empty.
2. **Settings > Agents > Answer Claude questions from the phone** (shown while Remote access is on): click **Uninstall…** if it is installed. It removes the hook from `~/.claude/settings.json`.
3. **Settings > Remote**: at Tailscale Serve click **Turn Off**, then switch off Remote access.
4. Quit Flockbook and move `Flockbook.app` to the Trash.
5. Delete what it kept: `~/Library/Application Support/Flockbook/`, `~/Library/Caches/HerdrDesk/` and its settings (`defaults delete dev.mclee.flockbook`).

Steps 1 and 2 back up each settings file first, next to it (`settings.json.flockbook-*.bak`, `config.toml.flockbook-*.bak`); delete those too when you no longer need them.

## Build

```sh
scripts/bundle.sh    # builds build/Flockbook.app (ad-hoc signed)
scripts/package.sh   # dist/Flockbook-<version>.zip and .dmg
scripts/test-update.sh build/update-test   # headless auto-update check with a throwaway key
(cd xplat && cargo build --release -p flockbook-modfeed)   # the Herdr app mod's helper
VERSION=0.7.0 scripts/package-mod.sh   # dist/Flockbook-herdr-mod-<version>.zip
```

