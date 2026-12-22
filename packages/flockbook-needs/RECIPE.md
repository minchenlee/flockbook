# Flockbook Needs you

One tab lists every agent that waits for you, across all your spaces, and shows what the picked one waits on: a
permission prompt as an approval card (Allow once, Deny), or a question with its options. Answer it
here, without finding its terminal. It is the Needs you screen of the
[Flockbook](https://github.com/minchenlee/flockbook) layout, on its own: it works in any layout, from the command
palette. It reads the prompts with Flockbook's helper, `flockbook-modfeed`.

![Flockbook Needs you](preview.png)

## What you see

A tab named "Needs you". Colors come from the theme.

- **Left** (340 px, a 1 px `border` on its right): "Needs you · N", then one 52 px row per waiting agent: the
  agent's icon, its name, "<space> · waits for you" (11.5 px, `muted`), and an 8 px `blocked` dot. The picked row is
  `selected`.
- **Right:** the picked agent's name (18 px, semibold), its title or "<space> · <tab>", then its card:
  - **Approval:** the tool and the command in a mono box, **1  Allow once** and **2  Deny**.
  - **Question:** the question, its options as numbered rows, and a box to type your own answer; several questions
    come one at a time ("question 1 of 2").
  - The agent waits in its terminal with no card the helper can read: **Answer in terminal** focuses its pane.
  - Before the card is read: "Reading what it waits for…"; when the helper finds no card: "It waits for you in its
    terminal. Go to its terminal to see why."
  - **Go to its terminal** (`accent`): focuses the agent's own pane.
- **Nobody waits:** a check, "All clear" and "No agent waits for you."

## How it behaves

- **Opening:** the palette's "Flockbook: Needs you" (`mod.open`) shows the space's Needs you tab, or opens one.
- **The list** follows Herdr's agent states live: an agent is listed while its status is blocked.
- **Keyboard:** ↑ ↓ choose the agent, 1-9 pick an answer, Enter sends it; on an approval Enter goes to the agent's
  terminal. When one is answered the next takes its place, and keys do nothing for the first half second.
- **Answering:** a press on a card's button (or its number key) sends that answer to the agent's terminal. Before
  every key the helper checks that the terminal still shows the same agent and the same prompt; a prompt that changed
  sends nothing. One approval goes out once per prompt.
- **Polling:** the helper is asked for the picked agent's card every half second, only while the tab is shown and the
  window is up.

## Built from

- **Files:** `mods/flockbook-needs/` only. No layout, theme or keys.
- **Mod** (`mod.json`: `"place": "none"`, `"focusable": true`, an `overlay` of kind `popup` sized 2×2 px, and the
  palette entry `{ "title": "Flockbook: Needs you", "command": "mod.open", "args": { "name": "flockbook-needs" } }`).
  `main.js`: opened by `mod.open`, it sees `props().overlay`, runs `tab.select` on the space's tab that holds a
  `flockbook-needs` pane, else `tab.new { space, name: "Needs you", mod: "flockbook-needs", props: { view: "needs" },
  focus: true }`, then closes itself. A copy with `props.view === "needs"` draws the tab (`needs.js`, with no top bar).
- **Copies:** every other file is a copy of the Flockbook mod's (`herdr-app/mods/flockbook/` in that repo), made by
  `scripts/mod-packages.mjs`, except `modname.js`, which names this mod. Change them there, not here.
- **herdr functions:** `spaces`, `agents`, `panes`, `focused`, `theme`, `props`, `run`, `shared`, `setShared`,
  `closeOverlay`, `exec`, `appHome`, `window`.
- **Commands it runs:** `tab.new`, `tab.select`, `agent.focus`.
- **Programs (tell the person):**
  - `flockbook-modfeed`, the helper, at `<herdr-app home>/flockbook/bin/flockbook-modfeed`. The mod runs it with
    `exec` (`version`, `card` to read the prompt, `approve` and `answer` on a press). The helper reads the screen
    with herdr-core (`hc`) and the agents' session logs, and sends keys to an agent's terminal only on your press.
- **Files outside its folder:** the agents' session logs (`~/.claude/projects/`, `~/.codex/sessions/` and the
  others the helper knows), and `<herdr-app home>/flockbook/` (the helper and its cache, `answered/`).
- **Network:** none.

## Install

1. Copy `mods/flockbook-needs/` into `<herdr-app home>/mods/`.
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
3. `herdr-app check <herdr-app home>/mods/flockbook-needs`.

## Watch out

- Without the helper the list still shows who waits, but no card: "It waits for you in its terminal."
- Keys go out only on a press, never on a timer.
- Built and tried on macOS. The helper needs herdr-core running.

## Done when

- `herdr-app check mods/flockbook-needs` passes.
- In any layout, the palette's "Flockbook: Needs you" opens a "Needs you" tab; running it again shows that tab.
- A Claude Code agent at a permission prompt is listed, its approval card shows the same command, and 1 allows it once.
- With no agent waiting, the tab says "All clear".
