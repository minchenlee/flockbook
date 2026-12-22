# Flockbook Usage

A small window that shows how much of each Claude Code and Codex account's limits is left: the 5-hour and weekly
windows, and each model's own limit, as the provider itself reports it. A notice comes at 20, 10 and 5% left. It
is the usage card of the [Flockbook](https://github.com/minchenlee/flockbook) layout, on its own: it works in any
layout, from the command palette. It reads the numbers with Flockbook's helper, `flockbook-modfeed`. Nothing is
estimated from tokens, and nothing is asked over the network.

![Flockbook Usage](preview.png)

## What you see

A 300 px window with no frame, centered the first time, then where you drop it. Colors come from the theme.

- **Header:** "Usage left" (13.5 px, semibold), "as each provider reports it" (11 px, `muted`), and a × that closes
  the window. Under it: "Bar: what is left · time: until it starts again".
- **One block per account** (Claude Code, then Codex): two rings (the outer one the week, the inner one the 5-hour
  window), the account's name, then a 22 px row per window: its label ("5h", "7d"), a 118 px bar of what is left (the
  `foreground` color, `blocked` under 20%), "N% left" and when it starts again ("2h"). Each model with its own
  limit gets its name and its own bars under that.
- **An old reading** (Claude Code: 10 minutes; Codex: an hour, as Codex writes its numbers only while it runs) is
  dimmed, with how old it is after the name.
- **Claude Code without Flockbook's status line:** "Off: Claude Code tells its limits to a status line only" and a
  **Turn on** button (see below).
- **No helper:** the line to install it. **No account:** "No Claude Code or Codex account was found on this
  computer."

## How it behaves

- **Opening:** the palette's "Flockbook: Usage" (`mod.open`) opens the window, and closes it when it is open.
- **Polling:** while the window is open the helper is asked once a minute. The window grows or shrinks to fit what
  it lists, in the same place.
- **Notices:** once for each level (20, 10, 5% left) of a window, until that window starts again. Off when the
  Flockbook settings file says `"quota_notice": "off"`; nothing shows when it says `"quota": "off"`.
- **Turn on:** Claude Code reports its limits only to a status line command. The button runs the helper's
  `statusline on`: it writes Flockbook's wrapper to `~/.config/flockbook/statusline/` and points Claude Code's
  `statusLine` at it in `~/.claude/settings.json`, after a backup. Your own status line still shows through the
  wrapper. The numbers come with Claude Code's next reply. It runs only on your press.

## Built from

- **Files:** `mods/flockbook-usage/` only. No layout, theme or keys.
- **Mod** (`mod.json`: `"place": "none"`, `"focusable": true`, an `overlay` of kind `popup` sized 2×2 px, and the
  palette entry `{ "title": "Flockbook: Usage", "command": "mod.open", "args": { "name": "flockbook-usage" } }`).
  `main.js`: opened by `mod.open`, it sees `props().overlay` and opens this mod again with
  `openOverlay({ mod: "flockbook-usage", props: { view: "quota", h }, kind: "window", frame: "none",
  key: "flockbook-usage", width: 300, height: h })`, then closes itself. The window is `quota.js`'s card, with no
  Pin buttons (there is no top bar to pin a mark to).
- **Copies:** every other file is a copy of the Flockbook mod's (`herdr-app/mods/flockbook/` in that repo), made by
  `scripts/mod-packages.mjs`, except `modname.js`, which names this mod. Change them there, not here.
- **herdr functions:** `theme`, `props`, `shared`, `setShared`, `openOverlay`, `closeOverlay`, `notify`, `exec`,
  `appHome`, `readTextFile`, `writeTextFile`.
- **Programs (tell the person):**
  - `flockbook-modfeed`, the helper, at `<herdr-app home>/flockbook/bin/flockbook-modfeed`. The mod runs it with
    `exec` (`version`, `quota`; `statusline on` only on the Turn on press). `quota` reads Claude Code's status line
    records (the wrapper's folder) and Codex's own session logs.
- **Files outside its folder:** `~/.codex/sessions/`, `~/.config/flockbook/statusline/`, `~/.claude/settings.json`
  (written only by Turn on, after a backup), and `<herdr-app home>/flockbook/` (the helper, `config.json` when you
  have the Flockbook layout).
- **Network:** none.

## Install

1. Copy `mods/flockbook-usage/` into `<herdr-app home>/mods/`.
2. Install the helper alone (no Flockbook layout, theme or keys), from the latest release, checked against its
   `SHA256SUMS`:

   ```sh
   curl -fsSL https://github.com/minchenlee/flockbook/releases/latest/download/install.sh | sh -s -- --helper-only
   ```

   On Windows, in PowerShell or cmd:

   ```powershell
   powershell -c "& ([scriptblock]::Create((irm https://github.com/minchenlee/flockbook/releases/latest/download/install.ps1))) --helper-only"
   ```

   With the Flockbook layout already installed, the helper is there: skip this step.
3. `herdr-app check <herdr-app home>/mods/flockbook-usage`.

## Watch out

- Claude Code's numbers need the status line wrapper (Turn on), and come only after its next reply. An API key
  account reports no limits.
- Notices come only while the window is open.
- Built and tried on macOS.

## Done when

- `herdr-app check mods/flockbook-usage` passes.
- In any layout, the palette's "Flockbook: Usage" opens the window; running it again closes it.
- With Claude Code's status line on, after a reply, its 5h and 7d bars show the same numbers as `/usage` in Claude Code.
