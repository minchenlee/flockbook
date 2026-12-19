# Flockbook Resources

The docs, artifacts, pull requests, commands and links the coding agent in your shown tab pointed you
to, as one block in your own layout. Grouped (Markdown, Web pages, PDFs, Images, Artifacts, PRs & CI,
Commands, Links), newest first, each row with when it was last mentioned. A click opens a link or a doc,
or copies a command. It follows the tab you show. It needs the Flockbook helper.

![Flockbook Resources](preview.png)

## What you see

One block, `{"mod": "flockbook", "props": {"view": "resources"}}`, as wide and tall as your layout makes it:

- A 46 px header: "Resources" (13 px, 600), a "This agent" chip, and the count ("N items · M removed").
  No close button: the block stays until you change the layout.
- Groups **Markdown** (.md), **Web pages** (.html, .htm), **PDFs**, **Images** (.png, .svg), **Other docs**,
  **Artifacts**, **PRs & CI**, **Commands**, **Links** (local servers too), each with its count. An empty
  group is not shown. A chevron on the group's title folds it.
- One row per resource: a 22 px icon square, the title (13 px, 550), the time since its last mention
  ("4m"), and a second line (11.5 px muted; a doc's folder and a command in mono). New since you last
  looked: a 6 px `accent` dot. A doc that is not there: dim, struck through, "· File not found".
- A group draws 30 rows, then "Show N more".
- While a long log is read the first time: a spinner and "Reading this chat…", then the items so far and
  "Loading earlier… 35%".
- Empty: "No resources yet". No agent in the shown tab: "No agent here".
- No helper: "No Flockbook helper" and "Install the Flockbook helper to see resources here:" and the one-line
  install (`curl -fsSL https://github.com/minchenlee/flockbook/releases/latest/download/install.sh | sh`). A helper too old for it: "Helper too old".

The block takes its colors from your theme.

## How it behaves

- It shows the resources of the agent in the tab you show, in any layout. Show another tab, and the list
  changes to its agent.
- A click on a web address opens it in the browser. A click on a doc (md, html, htm, pdf, png, svg; there
  now; an agent on this computer) opens it with `open` (`xdg-open` off macOS). A click on a command
  copies it (never runs it) and says "Copied.". A missing file only says why.
- Hovering a row shows **Copy** (not on a command), **Remove from list** and, when your layout also has a
  Flockbook Chat block, **Show in chat** (the chat scrolls to the reply that mentioned it).
- The block does not take the keyboard, and Esc does nothing in it.
- It asks the helper at most every few seconds while the block is open.

## Built from

**Add it to your layout.**

1. Copy `mods/flockbook/` to `<herdr-app home>/mods/flockbook/` (see Watch out).
2. In your own layout (`<herdr-app home>/layouts/<name>.json`), put a block where the list goes, for
   example a 300 px column on the right:

   ```json
   { "id": "resources", "type": "block", "size": { "px": 300 }, "content": { "mod": "flockbook", "props": { "view": "resources" } } }
   ```

3. Get the helper (below). The block says when it is missing.
4. The card has no `keys.json` and changes none of your keys.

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

- **Mod** `mods/flockbook/`, one mod with many views; `props.view` picks one. This card uses
  `resources` (`resources.js`). In the full Flockbook layout the same view is a window (⌘⇧R), with a
  close button and Esc; as a block it has neither.
- **Program** `flockbook-modfeed` at `<herdr-app home>/flockbook/bin/flockbook-modfeed`, its `resources`
  command: what the agent's session log points to (`~/.claude/projects/`, `~/.codex/sessions/` and the
  other agents' logs). One command per `exec`, JSON Lines back.
- **herdr functions**: `spaces`, `agents`, `focused`, `layout`, `props`, `shared`, `setShared`,
  `exec`, `appHome`, `theme`.
- **Shared state**: `flockbook.res.seen.<terminal>` (what you saw, for the dots),
  `flockbook.res.removed.<terminal>`, `flockbook.res.collapsed` (the folded groups).

## Watch out

- **One mod, two cards.** The Chat and Resources cards copy the same folder, `mods/flockbook/`, and
  so does the full Flockbook layout. Keep the folder name `flockbook`: the mod finds its own files and
  blocks by that name, so a renamed copy (`flockbook-2`) does not work. If `mods/flockbook/` is already
  there (from the Chat card or the full layout), it is the same mod: keep it, do not copy a second one.
  Use the newer of the two.
- The full Flockbook install (`install.sh`) checks each file it would overwrite against the files of its
  releases. A `mods/flockbook/` from this card that is newer than the latest release can make it stop;
  move that folder aside first, then run it.
- Tell the person before adding it: the mod runs programs (`exec` of the helper; `open` or `xdg-open`
  on a click), and the helper reads files outside the mod's folder (the agents' session logs). Once a
  day the helper asks `api.github.com` for the latest Flockbook release; `{"check_updates": false}` in
  `<herdr-app home>/flockbook/config.json` turns that off.
- Built and tried on macOS. As a block in another layout it is checked by the mod's unit tests.

## Done when

- `<herdr-app home>/flockbook/bin/flockbook-modfeed version` prints a JSON line with `"protocol"`.
- `herdr-app check mods/flockbook` passes.
- Your layout shows the Resources block; a tab with a Claude Code agent that named a link shows it under
  **Links**, and a click opens it in the browser.
- Without the helper, the block says "No Flockbook helper" and where to get it.
