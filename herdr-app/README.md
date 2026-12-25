# Flockbook for Herdr

Agent terminals are full of noise. Flockbook cuts the noise, so you read your agents with ease and find what they touched fast.

<picture>
  <source media="(prefers-color-scheme: light)" srcset="preview-chat-light.png">
  <img src="preview-chat.png" alt="Flockbook in the Herdr app: the sidebar, a conversation with tool chips, and the reply box" width="800">
</picture>

## Install

```sh
curl -fsSL https://github.com/minchenlee/flockbook/releases/latest/download/install.sh | sh
```

On Windows, in PowerShell or cmd (needs a release after v0.18.0):

```powershell
powershell -c "irm https://github.com/minchenlee/flockbook/releases/latest/download/install.ps1 | iex"
```

Then, in the Herdr app, run `layout.switch {"name": "flockbook"}`. `ctrl-shift-l` switches back to your own layout.

## What you get

Each agent shows as a chat: Markdown replies with code boxes and tables, and tool calls folded into short chips.

<table>
<tr><td width="50%" valign="top"><img src="preview-since.png" alt="The Since you left card above the reply box: time away, new messages, and a link to your last message"><br><b>Since you left</b>: come back to a chat after 5 minutes or more, and a card says how long you were away, how many messages came, and what the log shows. Turn on Summaries (off by default) and, for Claude Code, Codex and pi agents, a model adds two lines: the state of the work, and what it needs from you.</td>
<td width="50%" valign="top"><img src="preview-needs.png" alt="Needs you: the agents that wait, and the question one of them asks"><br><b>Needs you</b>: every agent that waits for you, with its question or approval card.</td></tr>
<tr><td width="50%" valign="top"><img src="preview-approval.png" alt="An approval card above the reply box: the command, Allow once and Deny"><br><b>Approval cards</b>: allow or deny a permission prompt, or answer a question, above the reply box.</td>
<td width="50%" valign="top"><img src="preview-slash.png" alt="The / list above the reply box: the agent's commands with their arguments and descriptions"><br><b>"/" commands</b>: type <code>/</code> in the reply box to pick from the agent's commands and skills. It works for Claude Code, Codex, pi, oh-my-pi, Antigravity CLI and Grok Build.</td></tr>
<tr><td width="50%" valign="top"><img src="preview-resources.png" alt="The Resources panel beside the chat: Markdown, web pages, PDFs, images, artifacts and PRs the session touched"><br><b>Resources (⌘⇧R)</b>: One panel lists the docs, links, artifacts, PRs and commands that the session touched.</td>
<td width="50%" valign="top"><img src="preview-phone.png" alt="The Phone page: the agents that need you, then each workspace"><br><b>Phone page</b>: read your agents on your phone, allow or answer them, and reply with text and images. It goes through Tailscale, so only your own devices reach it. It can notify you when an agent needs you or is done (on iPhone, add the page to the Home Screen first). Off by default; turn it on in the Flockbook settings.</td></tr>
<tr><td width="50%" valign="top"><img src="preview-overview-status.png" alt="Overview grouped by status: the agents that need you first, then the ones done and resting"><br><b>Overview</b>: every tab as a card, by status or by workspace.</td>
<td width="50%" valign="top"><img src="preview-terminal.png" alt="The agent's real terminal in a floating window over the chat"><br><b>Terminal</b>: ⌃` opens the agent's real terminal over the chat.</td></tr>
<tr><td width="50%" valign="top"><img src="preview-attach.png" alt="Two attached files above the reply box"><br><b>Reply box</b>: drop files on it, or paste an image.</td>
<td width="50%" valign="top"><img src="preview-sidebar.png" alt="The floating sidebar over the chat"><br><b>Floating sidebar</b>: ⌘B shows and hides it. Hidden, it slides out from the window's left edge.</td></tr>
</table>

More screenshots are in the [repository README](../README.md#flockbook-for-the-herdr-app).

Agents it reads: Claude Code, Codex, Grok Build, Cursor, pi, oh-my-pi (omp 18.9 or later) and Antigravity CLI (agy). It runs on macOS and Linux.

Flockbook is unofficial. It is not affiliated with Herdr, Inc.

If Flockbook helps you, a ⭐ helps others find it.

## For developers

Flockbook's reading view, rebuilt as a herdr-app layout and mod. It shows each coding agent as a
conversation instead of a terminal: a floating tab bar with one pill per agent, chat bubbles,
tool-call chips, a status tag row, and a composer.

It needs no change to herdr-app. Where herdr-app's mod API cannot do what Flockbook does, this
version comes close or leaves the feature out.

### Parts

| Path | What it is |
|---|---|
| `layouts/flockbook.json` | The window: a hidden sidebar and a stack of screens (chat, Needs you, Overview, the tab's panes). Each screen draws the top bar. |
| `mods/flockbook/` | One mod with several views. Each layout block picks one with `props.view`: `top`, `side`, `chat`, `needs`, `overview`; popups use `termbar` and `menu`. |
| `themes/` | Flockbook and Flockbook Mac themes, dark and light. |
| `test/` | Node tests with fake `gpui-kit`, `gpui-base` and `herdr` modules. |
| `keys.json` | The Flockbook shortcuts, in a `layout:flockbook` section (while this layout shows). Do not add a `mod:flockbook` section: with one, no key worked. |
| `install.sh` | In the release zip: runs this machine's helper (`bin/` on macOS, `remote/<target>/` on Linux, checked against `remote/SHA256SUMS`) as `flockbook-modfeed install`, which installs the layout, the mod, the themes, the keys and the helpers into your herdr-app home, without overwriting yours. |
| `install-isolated.sh` | Copies the same into a test herdr-app home, for development. |

The chat view reads conversations through a sidecar, `flockbook-modfeed`, built from this repo
(Rust: `cd xplat && cargo build --release -p flockbook-modfeed`). The mod finds it at
`<herdr-app home>/flockbook/bin/flockbook-modfeed`. Its protocol is in `docs/protocol.md`.

The layout and the mod work only together: the layout names the mod's views, and the mod expects
the layout's ids (`sidebar`, `screen`, `chat`, `tab`). The mod alone draws nothing (`place` is
`none`); the layout alone shows empty blocks where the views should be. The keys and themes are optional.

A mod cannot import files from another mod's folder, so all views live in one mod.

The sidebar column has the id `sidebar`, so herdr-app's own ⌘B (`layout.toggle:sidebar`) opens and closes it.

### Install in detail

This needs herdr-app on macOS or Linux. The mod runs programs: its helper `flockbook-modfeed` (which runs
`hc` and sends keys and text to an agent's terminal, only when you press or type) and, on macOS,
`osascript` (the file dialog). On Linux the + file dialog is off: drop files on the chat or paste an image. It reads the agents' session logs outside its folder (`~/.claude/projects/`,
`~/.codex/sessions/` and others; see `RECIPE.md`). It goes on the network only to check once a day for
a newer Flockbook (api.github.com); turn it off in the Flockbook settings (sidebar, **Flockbook**), which
also has the status row and the helper on other machines. They are kept in `flockbook/config.json`.

`flockbook-modfeed install` (the layout, the mod, the themes and the keys are built into the helper)
copies them into your herdr-app home, merges `keys.json`, puts the helper in `flockbook/bin/` and the
helpers for other machines in `flockbook/remote/<target>/` (checked against `SHA256SUMS`), and runs
`herdr-app check`. It needs no python3. It never overwrites what you
have: if a layout, mod or theme called flockbook is there and it did not put it there, it stops
and writes nothing. The one exception is an older Flockbook nobody changed (a gallery copy, an older
zip): each file whose checksum is one of an earlier version's is replaced, and the plan names the
version. A key you already use keeps your command. Add `--dry-run` to see the plan
first, or `--backup` to move files in the way to `flockbook/backup/<time>/` instead of stopping. The
home is `--home <folder>`, else `$HERDR_APP_HOME`, else `~/.config/herdr-app`.
`flockbook-modfeed uninstall` (in `flockbook/bin/`) takes it all out again; see [Uninstall](#uninstall).

In one line (macOS or Linux): it downloads the helpers and `SHA256SUMS` from the latest release,
stops if a sum does not match, and runs `flockbook-modfeed install` (add `-s -- --dry-run` after `sh`):

```sh
curl -fsSL https://github.com/minchenlee/flockbook/releases/latest/download/install.sh | sh
```

On Windows, `install.ps1` does the same with the helper for Windows (`flockbook-modfeed-x86_64-pc-windows-msvc.exe`,
not signed). With arguments:

```powershell
powershell -c "& ([scriptblock]::Create((irm https://github.com/minchenlee/flockbook/releases/latest/download/install.ps1))) --dry-run"
```

The release zip has no Windows helper.

From a release zip: download `Flockbook-herdr-mod-<version>.zip` from
<https://github.com/minchenlee/flockbook/releases>. It has this folder's layout, mod, themes, keys
and install scripts, a universal, signed `flockbook-modfeed` in `bin/`, and the helper for each
platform in `remote/<target>/` (`universal-apple-darwin`, `x86_64-unknown-linux-musl`,
`aarch64-unknown-linux-musl`) with `remote/SHA256SUMS`. Unzip it, then:

```sh
./install.sh --dry-run
./install.sh
```

From the repo (in its root):

```sh
(cd xplat && cargo build --release -p flockbook-modfeed)
xplat/target/release/flockbook-modfeed install --helper xplat/target/release/flockbook-modfeed
```

From the gallery (herdr.dev/layouts): the agent copies only `layouts/` and `mods/`. Get the
helper from a release or build it as above, and copy it to
`<herdr-app home>/flockbook/bin/flockbook-modfeed`. Without it the chat says the helper is
missing; the other views work.

Then pick the layout in herdr-app with `layout.switch {"name": "flockbook"}`. `ctrl-shift-l`
switches back to your own layout.

### Uninstall

1. If Flockbook put its helper on another machine, first right-click a tab on that machine and choose **Remove helper from …** (the item shows only when Helper on other machines is Ask). Then delete `~/.cache/flockbook` on that machine by hand.
2. Run the uninstall. Add `--dry-run` first to see what it removes:

   ```sh
   ~/.config/herdr-app/flockbook/bin/flockbook-modfeed uninstall
   ```

   If you installed into another herdr-app home (`--home` or `$HERDR_APP_HOME`), run that home's helper and add `--home <that folder>`; the last line of the install says the exact command. It turns off the Phone page if Flockbook settings turned it on, removes the layout, mod and theme files the install wrote, the Flockbook keys in `keys.json` that you did not change, and the `flockbook/` folder (the helper, your Flockbook settings, pasted images and state). A file you changed since the install stays, and it says which. Files that `install --backup` moved aside stay too, in `flockbook-backup/`.
3. If the Herdr app still shows Flockbook, press `ctrl-shift-l` to switch back to your own layout.

<details>
<summary>By hand (Flockbook 0.16.0 and older have no uninstall command)</summary>

The paths below are in the herdr-app home: `~/.config/herdr-app` by default, else `$HERDR_APP_HOME` or the `--home` you gave the install. Do steps 1 and 2 while the Flockbook layout still shows.

1. If you turned on the Phone page, turn it off in Flockbook settings (⌘⇧,). This stops the service and removes its file: `~/Library/LaunchAgents/dev.flockbook.serve.plist` on macOS, `~/.config/systemd/user/flockbook-serve.service` on Linux.
2. If Flockbook put its helper on another machine, right-click a tab on that machine and choose **Remove helper from …**. (The item shows only when Helper on other machines is Ask.) This deletes `~/.local/share/flockbook/helper` there. Then delete `~/.cache/flockbook` on that machine by hand.
3. Press `ctrl-shift-l` to switch back to your own layout.
4. Delete these from the herdr-app home:
   - `layouts/flockbook.json`
   - `mods/flockbook/` (the whole folder)
   - `themes/flockbook.json`, `themes/flockbook-light.json`, `themes/flockbook-mac.json` and `themes/flockbook-mac-light.json`
   - `flockbook/` (the whole folder). It holds the helper (`bin/`), the helpers for other machines (`remote/`), `install.json`, your Flockbook settings (`config.json`), pasted images (`paste/`), the Phone page's files (`serve/`, `uploads/`) and the helper's state, such as `cache.json`, `answered/`, `resources/`, `search/`, `history.idx`, `glance.json`, `glance-marks.json`, `drafts.json` (text you typed and did not send), `remote.json`, `summary.json`, `summary-usage.jsonl` and `update-check.json`.
   - `layouts/.state/flockbook.json`, if it is there. Flockbook reads it to know if the sidebar was open.
5. In `keys.json`, remove the `"layout:flockbook"` section. The install adds keys only to that section. If you added your own keys to it, remove only the Flockbook keys: they are listed in [keys.json](keys.json). A key that you set before the install kept your command, so it is yours.
6. If you used the Phone page, also delete `~/.flockbook/serve/` and, on macOS, `~/Library/Logs/flockbook-modfeed-serve.log`.

`flockbook/install.json` lists each layout, mod and theme file that the install wrote, with its SHA-256. Read it to see what Flockbook put in the home before you delete. A file whose hash is different is one you changed. The list does not include `keys.json` or the helpers.

</details>

### Try it in a test home

For development, install into a test home instead of your real one. `install-isolated.sh` refuses
`~/.config/herdr-app` and replaces its own earlier copy without asking:

```sh
mkdir -p /tmp/flockbook-test-home
./install-isolated.sh /tmp/flockbook-test-home path/to/flockbook-modfeed
HERDR_APP_HOME=/tmp/flockbook-test-home herdr-app check /tmp/flockbook-test-home/mods/flockbook
```

Then start herdr-app with `HERDR_APP_HOME=/tmp/flockbook-test-home` and pick the layout with
`layout.switch {"name": "flockbook"}`.

### Tests

```sh
npm test
```

### Release notes

Each change people can see adds one line to the repo's `docs/release-notes/next.md`.
