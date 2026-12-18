# Flockbook Chat

A reading view for the coding agent in your shown tab, as one block in your own layout. The agent's
conversation instead of its terminal: your messages in bubbles, its replies as markdown with rounded
code boxes and tables, tool calls folded into chips, and a reply box under it. When the agent asks
for permission or asks a question, a card above the reply box answers it. It follows the tab you
show. It needs the Flockbook helper.

![Flockbook Chat](preview.png)

## What you see

One block, `{"mod": "flockbook", "props": {"view": "chat"}}`, as wide and tall as your layout makes it:

- A reading column at most 760 px wide, 24 px gutters, centered.
- Your message: a right-aligned bubble, at most 78% of the column, 16 px corners, `raised`.
- The agent's reply: full-width markdown, 16 px text, 26 px lines. Code fences are 12 px rounded boxes
  (Menlo 13 px). Tables are 12 px rounded frames with a `raised` header row.
- Tool calls: a row of 28 px round chips ("Ran 3 commands"), each with ▾; a spinner while a call runs.
- A round 34 px ↓ button at the bottom center while you read older messages.
- The reply box under the chat, at most 800 px wide: a row of small tags (model, context, cost, folder,
  branch), then a rounded box with "Reply to the agent", + to attach files (macOS), and a round send button.
- A card between the chat and the reply box when the agent waits: an approval (the command, **1 Allow
  once**, **2 Deny**) or a question (its options, then **Send answer**).
- No agent in the shown tab: "No agent to show. Start one with +."
- No helper: "The Flockbook helper is missing. Install it with this command in a terminal:", the one-line
  install in a box, and **Copy install command**.
- Any other problem (the log not found or not readable, herdr-core not answering): one line, the helper's
  own message in full below it, and buttons: **Try again**, **Open terminal** (when the terminal is there)
  and **Copy details**.

The block takes its colors from your theme.

## How it behaves

- It shows the agent of the tab you show, in any layout. Show another tab, and the chat changes to its
  agent. A tab with two agents shows the focused one.
- It opens at the newest message and follows new ones. Scroll up to read older ones; ↓ goes back.
- Enter in the reply box sends the text to the agent's terminal. Drop files on the chat, or click +, to
  attach them. ⌘V attaches copied files or a screenshot, else types the text.
- On an approval card, 1 allows once and 2 denies. On a question card, 1-9 pick an option and Enter goes
  on or sends.
- It asks the helper only while its block is on screen.

## Built from

**Add it to your layout.**

1. Copy `mods/flockbook/` to `<herdr-app home>/mods/flockbook/` (see Watch out).
2. In your own layout (`<herdr-app home>/layouts/<name>.json`), put a block where the chat goes, for
   example beside your tabs:

   ```json
   { "id": "chat", "type": "block", "content": { "mod": "flockbook", "props": { "view": "chat" } } }
   ```

3. Get the helper (below). The chat says when it is missing.
4. Optional keys, in your layout's own section of `keys.json`
   (`"layout:<name>"`): `"cmd-f": "flockbook.find"`, `"cmd-g": "flockbook.find-next"`,
   `"cmd-shift-g": "flockbook.find-prev"`, `"cmd-alt--": "flockbook.text-smaller"`,
   `"cmd-alt-=": "flockbook.text-larger"`, `"cmd-alt-0": "flockbook.text-default"`. The card has no
   `keys.json`, so it changes none of your keys.

**The helper, on its own.** The gallery copies only `mods/`. The views read agents through a helper program, which you get on its own.
Put it in place by hand; this changes no layout and no keys:

```sh
B=https://github.com/minchenlee/flockbook/releases/latest/download
F=flockbook-modfeed-universal-apple-darwin   # Linux: flockbook-modfeed-x86_64-unknown-linux-musl or -aarch64-unknown-linux-musl
curl -fsSLO "$B/$F" && curl -fsSLO "$B/SHA256SUMS"
H="${HERDR_APP_HOME:-$HOME/.config/herdr-app}/flockbook/bin"
# Installs only when the sum matches ("<file>: OK"); on Linux use sha256sum -c - in place of shasum -a 256 -c -.
if grep " $F\$" SHA256SUMS | shasum -a 256 -c -; then
  mkdir -p "$H" && mv "$F" "$H/flockbook-modfeed" && chmod 755 "$H/flockbook-modfeed" &&
  "$H/flockbook-modfeed" version   # one JSON line with "protocol"
else echo "Checksum failed: nothing installed."; fi
```

Do not run the release's `install.sh` for this: it installs the whole Flockbook layout, keys and themes too.

**Parts.**

- **Mod** `mods/flockbook/`, one mod with many views; `props.view` picks one. This card uses `chat`
  (`chat.js`). The other views (`top`, `side`, `needs`, `overview`, `resources`, ...) are the
  full Flockbook layout's.
- **Program** `flockbook-modfeed` at `<herdr-app home>/flockbook/bin/flockbook-modfeed`. It reads each
  agent's session log (`~/.claude/projects/`, `~/.codex/sessions/`, `~/.grok/sessions/`,
  `~/.cursor/projects/`, `~/.pi/agent/sessions/`, `~/.gemini/antigravity-cli/`) and talks to herdr-core
  (`hc`) to read screens and send keys and text. One command per `exec`, JSON Lines back.
- **herdr functions**: `spaces`, `agents`, `panes`, `focused`, `layout`, `props`, `shared`,
  `setShared`, `nextCommand`, `exec`, `appHome`, `openOverlay`, `run`.
- **Commands it runs**: `layout.select {stack: "screen"}` only in a layout that has a stack `screen`
  (the full Flockbook layout); in a layout with no node `screen` it selects nothing.

## Watch out

- **One mod, two cards.** The Chat and Resources cards copy the same folder, `mods/flockbook/`, and
  so does the full Flockbook layout. Keep the folder name `flockbook`: the mod finds its own files and
  blocks by that name, so a renamed copy (`flockbook-2`) does not work. If `mods/flockbook/` is already
  there (from the Resources card or the full layout), it is the same mod: keep it, do not copy a second one.
  Use the newer of the two.
- The full Flockbook install (`install.sh`) checks each file it would overwrite against the files of its
  releases. A `mods/flockbook/` from this card that is newer than the latest release can make it stop;
  move that folder aside first, then run it.
- Tell the person before adding it: the mod runs programs (`exec` of the helper, and `osascript` for the
  file dialog); the helper runs `hc` and sends keys and text to agents' terminals, only on a press or a
  key; it reads files outside its folder (the agents' session logs). Once a day the helper asks
  `api.github.com` for the latest Flockbook release; `{"check_updates": false}` in
  `<herdr-app home>/flockbook/config.json` turns that off.
- Do not give a node of your own layout the id `screen`: the full Flockbook layout's stack has that id, and the chat selects its child `chat` there when you show another tab.
- Keys go out only on a press or a key, never on a timer. A reply goes only to the agent and
  conversation the chat showed.
- Built and tried on macOS. As a block in another layout it is checked by the mod's unit tests.

## Done when

- `<herdr-app home>/flockbook/bin/flockbook-modfeed version` prints a JSON line with `"protocol"`.
- `herdr-app check mods/flockbook` passes.
- Your layout shows the chat block; a tab with a Claude Code agent shows its conversation at the newest
  message, and a new reply appears without a click.
- Showing another agent's tab changes the chat to that agent.
- Typing in the reply box and pressing Enter puts the text into the agent's terminal.
