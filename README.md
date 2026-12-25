# Flockbook

**English** · [繁體中文](README.zh-TW.md) · [简体中文](README.zh-CN.md) · [日本語](README.ja.md) · [한국어](README.ko.md) · [Français](README.fr.md) · [Deutsch](README.de.md) · [Español](README.es.md) · [Русский](README.ru.md)

> **Unofficial.** Flockbook is not affiliated with, endorsed by, or supported by Herdr, Inc. It uses only Herdr's public APIs.

Agent terminals are full of noise. Flockbook cuts the noise, so you read your [Herdr](https://herdr.dev) agents with ease and find what they touched fast. Read what each agent did, see which one needs you, and reply in one place.

It comes in two forms: a **layout and mod for the Herdr app** (macOS and Linux), where new work goes, and a **native macOS app**.

**Built with AI.** AI coding agents write Flockbook: Claude Code writes the code, and a separate AI reviewer (Codex or Claude) checks each change. A human sets the direction, tests the app, and reviews every change. See [How this was built](#how-this-was-built).

## Highlights

### Read every agent as a conversation, and answer it there

Each Herdr tab that runs an agent shows as a chat instead of a noisy terminal.

- Replies are Markdown with code boxes and tables. Tool calls fold into short chips, so you see what the agent said and did, not every line it printed.
- A permission prompt or a question shows as a card above the reply box. Answer it with a click or a number key, without opening the terminal.
- Back after 5 minutes or more, a **Since you left** card says how long you were away, how many messages came, and what the log shows.
- **Needs you** lists every agent that waits, across all your spaces.
- Works with Claude Code, Codex, Grok Build, Cursor, pi, oh-my-pi and Antigravity CLI.

### Answer your agents from your phone

Turn on the **Phone page** and read your agents on your phone, allow or answer them, and reply.

- It goes through Tailscale, so only your own devices reach it.
- It can notify you when an agent needs you.
- Off by default; turn it on in the Flockbook settings.

## Quick start

**Ask an agent** (recommended). In the Herdr app, give this to any agent (Claude Code, Codex, …):

```text
Read ~/.config/herdr-app/AGENTS.md, then add this layout: https://github.com/minchenlee/flockbook/tree/main/herdr-app
```

The agent follows Herdr's own steps for shared layouts. It reads [`herdr-app/RECIPE.md`](herdr-app/RECIPE.md), tells you what the mod runs, and installs the layout, the mod and its helper.

**Or in one line** (macOS or Linux):

```sh
curl -fsSL https://github.com/minchenlee/flockbook/releases/latest/download/install.sh | sh
```

On Windows, in PowerShell or cmd (needs a release after v0.18.0):

```powershell
powershell -c "irm https://github.com/minchenlee/flockbook/releases/latest/download/install.ps1 | iex"
```

Then, in the Herdr app, run `layout.switch {"name": "flockbook"}`. `ctrl-shift-l` switches back to your own layout. To see the plan first, add `-s -- --dry-run` after `sh`; nothing is written. [Install](#install) has the other ways.

For the Mac app, see [Flockbook for Mac](#flockbook-for-mac).

## Flockbook for the Herdr app

<picture>
  <source media="(prefers-color-scheme: light)" srcset="herdr-app/preview-chat-light.png">
  <img src="herdr-app/preview-chat.png" alt="Flockbook in the Herdr app: the sidebar, a conversation with tool chips, and the reply box" width="800">
</picture>

The reading view runs inside the Herdr app window, with no change to the app:

- **Chat**: each tab with an agent shows as a conversation. Replies are Markdown with code boxes and tables; tool calls fold into short chips.
- **Since you left**: back on a chat after 5 minutes or more, a card says how long you were away, how many messages came, and what the log shows. Turn on **Summaries** (off by default) and, for Claude Code, Codex and pi agents, a model adds two lines: the state of the work, and what it needs from you.
- **"/" menu**: type `/` in the reply box to see the agent's commands, skills and command files (Claude Code, Codex, pi, oh-my-pi, Antigravity CLI and Grok Build).
- **Resources** (⌘⇧R): one panel lists the docs, links, artifacts, PRs and commands that the session touched.
- **Phone page**: read your agents on your phone, allow or answer them, and reply. It goes through Tailscale, so only your own devices reach it, and it can notify you when an agent needs you. Off by default; turn it on in the Flockbook settings.
- **Tab bar**: one capsule per tab, with its status: working, waiting for you, done or idle.
- **Approval and question cards**: answer a permission prompt or a question above the reply box.
- **Needs you** lists every agent that waits, and works from the keyboard. The top bar counts the ones out of sight, and ⌘J goes to the next. **Overview** shows every tab as a card.
- **Sidebar** with your spaces. ⌘B shows and hides it; hidden, it slides out from the window's left edge.
- **Stop** (⌘.): stops the turn of a working Claude Code, Codex, pi or omp agent.
- **Terminal**: the agent's real terminal is one key away (⌃`).

<table>
<tr><td width="50%" valign="top"><img src="herdr-app/preview-since.png" alt="The Since you left card above the reply box: time away, new messages, and a link to your last message"><br><sub><b>Since you left</b>: back after 5 minutes or more, a card says what came while you were away.</sub></td><td width="50%" valign="top"><img src="herdr-app/preview-needs.png" alt="Needs you: the agents that wait, and the question one of them asks"><br><sub><b>Needs you</b>: every agent that waits, with its question or approval card.</sub></td></tr>
<tr><td width="50%" valign="top"><img src="herdr-app/preview-approval.png" alt="An approval card above the reply box: the command, Allow once and Deny"><br><sub><b>Approval card</b>: allow or deny a permission prompt above the reply box (1 / 2).</sub></td><td width="50%" valign="top"><img src="herdr-app/preview-slash.png" alt="The / list above the reply box: the agent's commands with their arguments and descriptions"><br><sub><b>"/" menu</b>: type / to pick from the agent's commands and skills.</sub></td></tr>
<tr><td width="50%" valign="top"><img src="herdr-app/preview-resources.png" alt="The Resources panel beside the chat: Markdown, web pages, PDFs, images, artifacts and PRs the session touched"><br><sub><b>Resources (⌘⇧R)</b>: The docs, links, artifacts, PRs and commands the session touched, in one panel.</sub></td><td width="50%" valign="top"><img src="herdr-app/preview-phone.png" alt="The Phone page: the agents that need you, then each workspace"><br><sub><b>Phone page</b>: read and answer your agents on your phone, through Tailscale.</sub></td></tr>
<tr><td width="50%" valign="top"><img src="herdr-app/preview-overview.png" alt="Overview: every tab as a card, grouped by workspace"><br><sub><b>Overview by workspace</b>: every tab as a card, in its workspace.</sub></td><td width="50%" valign="top"><img src="herdr-app/preview-overview-status.png" alt="Overview grouped by status: the agents that need you first, then the ones done and resting"><br><sub><b>Overview by status</b>: the agents that need you first, then the rest.</sub></td></tr>
<tr><td width="50%" valign="top"><img src="herdr-app/preview-terminal.png" alt="The agent's real terminal in a floating window over the chat"><br><sub><b>Terminal</b>: ⌃` opens the agent's real terminal over the chat.</sub></td><td width="50%" valign="top"><img src="herdr-app/preview-attach.png" alt="Two attached files above the reply box"><br><sub><b>Reply box</b>: drop files or click + to attach them; ⌘V pastes an image.</sub></td></tr>
<tr><td width="50%" valign="top"><img src="herdr-app/preview-menu.png" alt="The right-click menu of a tab"><br><sub><b>Tab menu</b>: right-click a tab to rename or move it, open its terminal, put it away or close it.</sub></td><td width="50%" valign="top"><img src="herdr-app/preview-sidebar.png" alt="The floating sidebar over the chat"><br><sub><b>Floating sidebar</b>: hidden, it slides out when the pointer reaches the window's left edge.</sub></td></tr>
</table>

A small helper, `flockbook-modfeed`, reads the agents' session logs for the chat. The cards follow the same safety rules as the Mac app: each key checks first that the terminal still shows the same agent and the same prompt, one approval goes out once per prompt, and a reply goes only to the conversation the chat showed.

### Install

**In one line** (macOS or Linux): the command in [Quick start](#quick-start). It downloads the helper for your machine from the latest release, checks it against the release's `SHA256SUMS`, and runs `flockbook-modfeed install`.

**From the release zip**, to look first: download `Flockbook-herdr-mod-<version>.zip` from the [latest release](https://github.com/minchenlee/flockbook/releases/latest). It has the layout, the mod and the helper for every platform. Unzip it, then:

```sh
./install.sh --dry-run   # see what it does; nothing is written
./install.sh
```

**From the [Herdr layout gallery](https://herdr.dev/gallery/)**: the gallery copies the layout and the mod, but not the helper, so the chat says the helper is missing. Run the one-line install too; it upgrades a gallery copy that nobody changed.

The install never overwrites what you have: if a layout, mod or theme called flockbook is there and it did not put it there, it stops and writes nothing. Run it again with `--backup` to move those files to `flockbook/backup/` first (in the one-line install, put `-s -- --backup` after `sh`). An older Flockbook that nobody changed (a gallery copy, an older zip) is upgraded in place. [herdr-app/README.md](herdr-app/README.md) has the details, and [herdr-app/RECIPE.md](herdr-app/RECIPE.md) describes every part of the mod.

#### Uninstall

```sh
~/.config/herdr-app/flockbook/bin/flockbook-modfeed uninstall --dry-run   # see what it removes
~/.config/herdr-app/flockbook/bin/flockbook-modfeed uninstall
```

It removes what the install wrote and keeps any file you changed since. If Flockbook put its helper on another machine, remove it there first, and for another herdr-app home add `--home <that folder>`. [herdr-app/README.md](herdr-app/README.md#uninstall) has every step, and the steps by hand for Flockbook 0.16.0 and older.

### Keys

| Key | Action |
| --- | --- |
| `⌘B` | Show or hide the sidebar |
| `⌘K` | Command palette |
| `⌘⇧I` | Needs you |
| `⌘J` | Next agent that waits for you |
| `⌘.` | Stop the agent's turn |
| `⌘⇧\` | Overview |
| `⌘⇧H` | History (with the History setting on) |
| `⌘⇧R` | Resources |
| `⌘F` / `⌘G` / `⌘⇧G` | Find in the chat, next, previous |
| `` ⌃` `` | The agent's terminal |
| `⌘1` … `⌘9` | Go to a tab |
| `⌘⇧,` | Flockbook settings |

The install adds a key only where you don't already use it. The full list is in [herdr-app/keys.json](herdr-app/keys.json).

**Status: preview.** Built and tried on macOS; the helper also runs on Linux (x86_64 and arm64), where the + file dialog is off (drop files or paste an image instead). Agents it reads: Claude Code, Codex, Grok Build, Cursor, pi, oh-my-pi (omp) and Antigravity CLI (agy). omp needs version 18.9 or later: older omp does not report its status (OSC 7501), so Herdr does not list it as an agent and its tab shows the terminal (run `omp update`).

## Flockbook for Mac

A native macOS app (macOS 15 or later) with the same reading view, outside the Herdr app. It also has remote access from your phone over Tailscale, phone notifications, queued messages and an embedded terminal. It has the "Since you left" card, Summaries and the Resources panel too.

**[Download for macOS](https://github.com/minchenlee/flockbook/releases/tag/v0.18.0)** · [Website](https://flockbook.mclee.dev) · [Features, remote access and build](docs/mac-app.md) · [Uninstall](docs/mac-app.md#uninstall)

<picture>
  <source media="(prefers-color-scheme: dark)" srcset="docs/media/conversation-dark.png">
  <img src="docs/media/conversation-light.png" alt="Flockbook for Mac: the conversation view" width="800">
</picture>

## Linux and Windows (in progress)

The Rust code in `xplat/` is an early port of Flockbook to Linux and Windows, built with [iced](https://iced.rs). It is not released yet, and it is the reason this repository shows Rust. The macOS app is the Swift code at the repository root and does not use `xplat/`.

## Privacy

Flockbook runs locally. It reads agent session logs on your Mac (`~/.claude/projects/`, `~/.codex/sessions/`, `~/.grok/sessions/`, `~/.cursor/projects/`, `~/.pi/agent/sessions/`, `~/.omp/agent/sessions/`, `~/.gemini/antigravity-cli/`) and talks to Herdr through its local socket. It has no telemetry. It goes on the network only for the hourly update check (you can turn it off) and, when you turn them on, for remote access over Tailscale or your local network and for phone notifications through the phone's push service. The Herdr app mod and its helper read the same session logs and talk to herdr-core (`hc`) on your Mac; they go on the network only to check api.github.com once a day for a newer release (turn it off in the mod's Flockbook settings).

In the Herdr app mod, Summaries are off by default. When they are on, the helper runs a coding agent's program (Claude Code, Codex or pi) once for each finished turn of an agent on this machine. The program gets your last message (at most 1,500 characters), the end of the agent's reply (at most 6,000 characters) and one line of facts from the log (files edited, commands run, the last failed command, the test state). It sends this text to its model provider under your account. With the default choice, **Each agent's own**, it is the program of the agent that wrote the turn; an agent of another program gets no summary. Claude Code and Codex run without your settings files for them, so a model provider that you set only there is not used. Flockbook sends the text nowhere else. It keeps only the latest summary of each agent in `flockbook/summary.json`, and a count of each run, with no text, in `flockbook/summary-usage.jsonl`.

## How this was built

Flockbook was developed with extensive help from AI: [Claude Code](https://claude.com/claude-code) (Anthropic) writes most of the code, and a separate AI reviewer (Codex or Claude) checks each change. The repository is open; read the code and judge it on its merits.

<details>
<summary>About the process</summary>

My role is direction, not authorship:

- Product direction: deciding what to build and why
- Testing: using the app every day, finding bugs, checking that features behave
- Review: reading the changes before they land, with an AI review on top for security and correctness
- Measurement: hang and performance fixes are checked with real samples and timings on my own Mac

I'm disclosing this because it's true and because the code should stand on its own. If something is wrong, [open an issue](https://github.com/minchenlee/flockbook/issues).

</details>

## Contributing

Pull requests are welcome, including ones written with AI tools. Read [CONTRIBUTING.md](CONTRIBUTING.md) first: it tells you how to build, test, and send a change. Ask questions and suggest features in [Discussions](https://github.com/minchenlee/flockbook/discussions). Report security problems as [SECURITY.md](SECURITY.md) says.

## Contributors

Thanks to everyone who has contributed to Flockbook:

<!-- ALL-CONTRIBUTORS-LIST:START - Do not remove or modify this section -->
<!-- prettier-ignore-start -->
<!-- markdownlint-disable -->
<table>
  <tbody>
    <tr>
      <td align="center" valign="top" width="14.28%"><a href="https://github.com/minchenlee"><img src="https://github.com/minchenlee.png?s=100" width="100px;" alt="Min-Chen Lee"/><br /><sub><b>Min-Chen Lee</b></sub></a><br /><a href="#code-minchenlee" title="Code">💻</a> <a href="#doc-minchenlee" title="Documentation">📖</a> <a href="#design-minchenlee" title="Design">🎨</a> <a href="#infra-minchenlee" title="Infrastructure (Hosting, Build-Tools, etc)">🚇</a></td>
      <td align="center" valign="top" width="14.28%"><a href="https://github.com/AgustinRamiroDiaz"><img src="https://github.com/AgustinRamiroDiaz.png?s=100" width="100px;" alt="Agustín Díaz"/><br /><sub><b>Agustín Díaz</b></sub></a><br /><a href="https://github.com/minchenlee/flockbook/commits?author=AgustinRamiroDiaz" title="Code">💻</a> <a href="#platform-AgustinRamiroDiaz" title="Packaging/porting to new platform">📦</a></td>
      <td align="center" valign="top" width="14.28%"><a href="https://github.com/choru-k"><img src="https://github.com/choru-k.png?s=100" width="100px;" alt="Cheol Kang"/><br /><sub><b>Cheol Kang</b></sub></a><br /><a href="https://github.com/minchenlee/flockbook/commits?author=choru-k" title="Code">💻</a></td>
      <td align="center" valign="top" width="14.28%"><a href="https://github.com/OMKE"><img src="https://github.com/OMKE.png?s=100" width="100px;" alt="Omar Iriskic"/><br /><sub><b>Omar Iriskic</b></sub></a><br /><a href="https://github.com/minchenlee/flockbook/commits?author=OMKE" title="Code">💻</a></td>
      <td align="center" valign="top" width="14.28%"><a href="https://github.com/MisterSands"><img src="https://github.com/MisterSands.png?s=100" width="100px;" alt="Christopher Sands"/><br /><sub><b>Christopher Sands</b></sub></a><br /><a href="https://github.com/minchenlee/flockbook/commits?author=MisterSands" title="Code">💻</a> <a href="#platform-MisterSands" title="Packaging/porting to new platform">📦</a></td>
      <td align="center" valign="top" width="14.28%"><a href="https://github.com/gavbaa"><img src="https://github.com/gavbaa.png?s=100" width="100px;" alt="George Vilches"/><br /><sub><b>George Vilches</b></sub></a><br /><a href="https://github.com/minchenlee/flockbook/commits?author=gavbaa" title="Code">💻</a> <a href="#bug-gavbaa" title="Bug reports">🐛</a></td>
      <td align="center" valign="top" width="14.28%"><a href="https://github.com/LexingtonStanley"><img src="https://github.com/LexingtonStanley.png?s=100" width="100px;" alt="LexingtonStanley"/><br /><sub><b>LexingtonStanley</b></sub></a><br /><a href="https://github.com/minchenlee/flockbook/commits?author=LexingtonStanley" title="Code">💻</a></td>
    </tr>
  </tbody>
</table>

<!-- markdownlint-restore -->
<!-- prettier-ignore-end -->

<!-- ALL-CONTRIBUTORS-LIST:END -->

See [CONTRIBUTORS.md](CONTRIBUTORS.md) for the full list and what each person did.

## License

MIT. See [LICENSE](LICENSE) and [THIRD_PARTY_NOTICES.md](THIRD_PARTY_NOTICES.md).
