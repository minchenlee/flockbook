# Flockbook Chat

Read an agent's conversation as a chat, in a tab beside its terminal: your messages as bubbles, the agent's replies
drawn as Markdown (headings, lists, code, tables), pictures as thumbnails, tool calls folded into one row ("Ran 2
commands") that opens on a click. Reply from the box under it, attach files, and answer its approval prompts and
questions on cards. It is the chat screen of the [Flockbook](https://github.com/minchenlee/flockbook) layout, on its
own: it works in any layout, from the command palette. It reads the agents' own session logs with Flockbook's
helper, `flockbook-modfeed`. Claude Code and Codex, and the other agents the helper knows.

![Flockbook Chat](preview.png)

## What you see

A tab named "Chat · <agent>". Colors come from the theme.

- **The conversation**, newest at the bottom, in a virtual list (long chats stay fast; older messages load as you
  scroll up). Your messages are bubbles on the right; the agent's replies are full-width Markdown. A tool row shows
  what ran, folded; a click shows each call. A footer after each turn: "01:41 · Worked 36s · 2 tools".
- **A card** above the reply box while the agent waits for you: an approval (the tool and command, **Allow once**,
  **Deny**) or a question with its options.
- **The reply box** at the bottom, with a row of tags: the model, effort, context left, cost, folder, branch and
  agent. Enter sends, ↑ in the empty box brings back what you sent before, and **Stop** ends the turn of a working
  Claude Code, Codex, pi or omp agent. A sent message shows under the chat until the log has it. Text you typed and
  did not send stays with its conversation. "+" (macOS) or a drop attaches files; ⌘V pastes a copied image.
- **Right-click a message:** Copy message, Copy code (on a code block), Open picture (on a thumbnail).
- **No agent** for this tab: "Pick an agent to read" and a row for each running agent; a click shows it here.
- **No helper:** what is missing and a **Copy install command** button (the helper alone).

## How it behaves

- **Opening:** the palette's "Flockbook: Chat" (`mod.open`) on an agent's tab opens "Chat · <agent>" for that
  agent, or shows that tab when the space has one. On a tab with no agent it opens a "Chat" tab to pick one in.
- **Bound to its agent:** the tab keeps showing the agent it was opened for, whatever tab you go to. When that
  agent stops, the tab says so and lists the others.
- **Reading:** every 2 seconds the helper is asked what changed in the log (a cursor, so only the new rows come),
  only while the tab is shown and the window is up.
- **Sending:** Enter sends the typed text to the agent's terminal through the helper's `send`. Answers on a card go the same way, once per prompt, only on your press.

## Built from

- **Files:** `mods/flockbook-chat/` only. No layout, theme or keys.
- **Mod** (`mod.json`: `"place": "none"`, `"focusable": true`, an `overlay` of kind `popup` sized 2×2 px, and the
  palette entry `{ "title": "Flockbook: Chat", "command": "mod.open", "args": { "name": "flockbook-chat" } }`).
  `main.js`: opened by `mod.open`, it sees `props().overlay`, runs `tab.select` on the space's tab named
  "Chat · <agent>" that holds a `flockbook-chat` pane, else `tab.new { space, name, mod: "flockbook-chat",
  props: { view: "chat", agent: <the agent's terminal address> }, focus: true }`, then closes itself. A copy with
  `props.view === "chat"` draws the tab (`chat.js`, with no top bar); `"menu"` and `"viewer"` are its right-click
  menu and picture viewer popups.
- **Copies:** every other file is a copy of the Flockbook mod's (`herdr-app/mods/flockbook/` in that repo), made by
  `scripts/mod-packages.mjs`, except `modname.js`, which names this mod. Change them there, not here.
- **herdr functions:** `spaces`, `agents`, `panes`, `focused`, `theme`, `props`, `settings`, `run`, `shared`,
  `setShared`, `openOverlay`, `closeOverlay`, `notify`, `exec`, `appHome`, `readTextFile`, `writeTextFile`,
  `window`, `layout`.
- **Commands it runs:** `tab.new`, `tab.select`, `agent.focus` ("Open terminal" focuses the agent's own pane).
- **Programs (tell the person):**
  - `flockbook-modfeed`, the helper, at `<herdr-app home>/flockbook/bin/flockbook-modfeed`. The mod runs it with
    `exec`: `feed` to read the log, `status` for the tags, `card` for the prompt, `picture` for thumbnails, `queue`
    for sent messages that wait; `send`, `approve`, `answer`, `interrupt` (Stop) and `paste-image` only on your press. The helper reads the screen with herdr-core (`hc`).
  - On macOS, "+" runs `osascript` for the file dialog.
- **Files outside its folder:** the agents' session logs (`~/.claude/projects/`, `~/.codex/sessions/` and the
  others the helper knows), and `<herdr-app home>/flockbook/` (the helper, its cache, `paste/` for pasted images,
  `drafts.json` for text not sent).
- **Network:** none.

## Install

1. Copy `mods/flockbook-chat/` into `<herdr-app home>/mods/`.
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
3. `herdr-app check <herdr-app home>/mods/flockbook-chat`.

## Watch out

- Find in the chat (⌘F) and the layout's other keys come with the Flockbook layout's keys only; this mod adds none.
- A new agent has no log until its first message: "Flockbook has not found this agent's log yet."
- Keys go to a terminal only on your press (Enter, a card's button), never on a timer.
- Built and tried on macOS. The helper needs herdr-core running.

## Done when

- `herdr-app check mods/flockbook-chat` passes.
- On a Claude Code agent's tab, the palette's "Flockbook: Chat" opens "Chat · <agent>" with its conversation; running
  it again from that agent's tab shows the same tab.
- A reply typed there and sent with Enter shows up in the agent's terminal and then in the chat.
