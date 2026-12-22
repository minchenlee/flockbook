# Flockbook Resources

One window lists what the focused agent's session touched: the docs it wrote or read, web pages, PDFs, images,
artifacts, pull requests and CI runs, the commands it gave you, and the links it mentioned. Click to open a doc
or a page, copy a command, and see which ones are new since you last looked. It is the Resources panel of the
[Flockbook](https://github.com/minchenlee/flockbook) layout, on its own: it works in any layout, from the
command palette. It reads the agents' session logs with Flockbook's helper, `flockbook-modfeed`.

![Flockbook Resources](preview.png)

## What you see

A frameless window, 320 px wide and 80% of the Herdr window's height (`height: 0.8`), centered the first time;
drag it anywhere and it opens there next time (`key: "flockbook-resources"`). Colors come from the theme. Inside:

- A 46 px header: "Resources" (13 px, 600), a "This agent" chip, and ×.
- Groups, each with its count, in this order: **Markdown**, **Web pages**, **PDFs**, **Images**, **Other docs**,
  **Artifacts**, **PRs & CI**, **Commands**, **Links** (local servers too). A group with nothing in it is not shown.
  A click on a group's title folds it, for every agent and over a restart. A group draws 30 rows, then "Show N more".
- One row per resource: a 22 px icon square, the title, the time since its last mention ("4m"), and a second line
  (a doc's folder, a command in mono). New since you last looked: a 6 px `accent` dot. A doc that is not there any
  more is dim and struck through, with "· File not found".
- Hovering a row shows **Copy** (not on a command) and **Remove from list**. A pull request row shows its state and
  checks (PR status, on by default).
- Empty: "No resources yet", once all of the log is read. A long Claude Code or Codex log comes in parts, newest
  first, with "Loading earlier… 35%" at the end of the list until the last part.
- With no helper: "No Flockbook helper" and the one-line install of the helper alone.

## How it behaves

- **Opening:** the palette's "Flockbook: Resources" (`mod.open`) opens the window; run it again, or press Esc or ×,
  to close it. The window follows the focused agent: focus another agent's pane and it shows that agent's list.
- **Clicks:** a web address opens in the browser; a doc (md, html, htm, pdf, png, svg; on this computer) opens with
  `open` (`xdg-open` off macOS); a command is copied, never run ("Copied.").
- **Polling:** the window asks the helper every few seconds while it is open, and not at all while it is closed.

## Built from

- **Files:** `mods/flockbook-resources/` only. No layout, theme or keys.
- **Mod** (`mod.json`: `"place": "none"`, `"focusable": true`, an `overlay` of kind `popup` sized 2×2 px, and the
  palette entry `{ "title": "Flockbook: Resources", "command": "mod.open", "args": { "name": "flockbook-resources" } }`).
  `main.js`: opened by `mod.open`, it sees `props().overlay`, opens the Resources window (`openOverlay` of this mod with
  `props.view: "resources"`, kind `window`, frame `none`, key `flockbook-resources`, width 320, height 0.8) or closes it
  when it is open, then closes itself. Any copy
  with `props.view === "resources"` draws the window (`resources.js`).
- **Copies:** every other file is a copy of the Flockbook mod's (`herdr-app/mods/flockbook/` in that repo), made by
  `scripts/mod-packages.mjs`, except `modname.js`, which names this mod. Change them there, not here.
- **Shared state:** the `flockbook.res.*` keys (the open window, the lists, the folded groups, what was seen and
  removed) and `flockbook.agent`. They are the same keys the Flockbook layout uses, so the two agree when both are
  installed.
- **herdr functions:** `spaces`, `agents`, `panes`, `focused`, `theme`, `props`, `shared`, `setShared`, `openOverlay`,
  `closeOverlay`, `exec`, `appHome`, `readTextFile`, `window`.
- **Programs (tell the person):**
  - `flockbook-modfeed`, the helper, at `<herdr-app home>/flockbook/bin/flockbook-modfeed`. The mod runs it with
    `exec` (`version`, `resources`, `open-check` to see that a doc is still there, and `pr-status`). It reads the
    agents' session logs. This mod sends no keys or text to any terminal.
  - `open` (macOS) or `xdg-open` (Linux), only when you click a doc.
  - `gh`, through the helper, only for the PR status of a pull request row when that setting is on.
- **Files outside its folder:** the agents' session logs (`~/.claude/projects/`, `~/.codex/sessions/`,
  `~/.grok/sessions/`, `~/.cursor/projects/`, `~/.pi/agent/sessions/`, `~/.gemini/antigravity-cli/`), and
  `<herdr-app home>/flockbook/` (the helper, `config.json`, and its cache).
- **Network:** only `gh` reading a pull request's state and checks from GitHub, for the PR rows (on by default; off
  with `{"pr_status": "off"}` in `<herdr-app home>/flockbook/config.json`).

## Install

1. Copy `mods/flockbook-resources/` into `<herdr-app home>/mods/`.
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
3. `herdr-app check <herdr-app home>/mods/flockbook-resources`.

## Watch out

- The window needs the helper. Without it, it says so and shows the install command.
- Herdr gives a mod no window size, so the window does not follow the window's width as the Flockbook layout's
  does; drag it where you want it.
- A layout switch closes it (Herdr closes overlay windows then); open it again from the palette.
- Built and tried on macOS. The helper needs herdr-core running.

## Done when

- `<herdr-app home>/flockbook/bin/flockbook-modfeed version` prints a JSON line with `"protocol"`.
- `herdr-app check mods/flockbook-resources` passes.
- In any layout, the palette's "Flockbook: Resources" opens the window; with a Claude Code agent focused that has
  linked a page or written a Markdown file, the window lists it, and a click opens it.
- Running the palette entry again closes the window.
