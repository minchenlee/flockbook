# Flockbook

Each agent tab shows as a conversation instead of a noisy terminal: your messages in bubbles, the
agent's replies as markdown with tables and rounded code boxes, and tool calls folded into chips.
When an agent asks for permission or asks a question, a card above the reply box answers it. Needs
you lists every agent that waits. Resources lists the docs, links and PRs the session touched. A
floating bar at the top has one capsule per tab with a status mark.

![Flockbook](preview.png)

## What you see

The window has no title bar. The macOS window buttons sit at 18, 22. The theme is black and white
(`flockbook` dark, `flockbook-light` light); the Mac themes (`flockbook-mac`, `flockbook-mac-light`)
use blue `#007aff` for working, green `#34c759` for done and orange `#ff9500` for blocked.
Dark colors: the base colors are the same as `flockbook-mac`. The window shows `#202020` behind the
chat and the sidebar alike (the theme names canvas `#202020` and chrome `#1c1c1c`; the window paints
both `#202020`), raised `#262626`, hover `#2e2e2e`, selected `#383838`, text selection `#3a3a3a`,
border `#363636`, muted `#9a9a9a`, dim `#707070` (3.3:1 on the canvas, as before), accent and
foreground `#ededed`.

Left to right:

1. **Sidebar** (250 px, 220 to 320, hidden by default, `chrome` background, 1 px `border` divider).
   Top to bottom:
   - A 56 px header with a round 28 px sidebar button, at the same spot as the bar's sidebar button.
   - Rows, 30 px tall, 13 px text, a 22 px icon column: **New tab**, **Needs you** (an orange pill
     with the count when agents wait), **Overview**, **History** (only with the setting History on). The row for the shown screen is `selected`.
   - A "Workspaces" heading (11.5 px, semibold, muted) with a small + on the right.
   - One 34 px row per space: a 22 px monogram square (two letters, 10.5 px), the name, and the
     status marks of its tabs on the right (all up to 5, else the first 3 and "+N").
     Drag a row up or down to move the workspace (`space.move`): a 2 px `accent` line in the gap
     shows where it goes, the row dims, and the release moves it there. A move under 4 px is a
     click. Leaving the list, another mouse button or a press elsewhere cancels. The same in the
     floating sidebar. The tab drag in the top bar and this one share `drag.js`.
   - At the bottom: the update line when a newer Flockbook is out (a `raised` 8 px box: "Flockbook
     X.Y.Z is out", then **Copy install command** and **Not now**), a **Flockbook** row (the
     Flockbook settings dialog), and **Settings**.
   While the sidebar is hidden and a newer Flockbook is out, the top bar's sidebar button has a 7 px
   `accent` dot, until the sidebar opens (docked or floating) or **Not now**.
2. **Work area**: the top bar, then a stack of four screens under it.
   - **Top bar** (56 px, `background`, the only part that moves the window). The sidebar button (28 px,
     round) sits right of the window buttons while the sidebar is hidden.
     Centered: a tab capsule and a tools capsule, both 38 px tall, fully round, `chrome` with a 1 px
     border and a small shadow.
     - The tab capsule has one 30 px pill per tab that is not put away: a status mark, then the
       label (13 px, at most 170 px, cut with an ellipsis). The shown tab is `selected`, semibold,
       with a × to close it. The capsule scrolls sideways when the tabs do not fit.
     - The tools capsule has **+** (new tab) and a terminal button (the agent's terminal). With the
       setting Usage on and an account found: two rings (18 px), one inside the other, last in the
       capsule, for one account: the pinned one (config.json `quota_pin`: `claude` or `codex`), or
       with `auto` (the default) the shown agent's account, else the first with a reading. Outer:
       the week; inner: five hours. Each ring is a track (`border`) with an arc for the share left,
       clockwise from the top, drawn to the nearest 5% (never empty while something is left, never
       full when something is used); the arc is `blocked` (orange) under 20% left. A reading older
       than 10 minutes is dim; an account without a reading shows the tracks alone. The tooltip
       has the numbers. A click opens the **usage card**, a 300 px popup at the pointer: "Usage
       left", then a block for each account (rings, name, a **Pin** button; a row for each window
       with its label, a 118 px bar of the share left, "81% left" and when it starts again; under
       them each model's own limit, by its name or id, with the same rows; or one line of why
       there is no reading), then "Top bar: the account of the agent on screen" with Follow / Following (`auto`).
       Pin saves `quota_pin`; the pinned one says "Pinned".
   - **Chat**: a reading column at most 760 px wide, 24 px gutters, centered.
     - User message: a right-aligned bubble, at most 78% of the column, 16 px corners, `raised`.
       "1 image" or "N images" under it when it had pictures.
     - Agent reply: full-width markdown, 16 px text, 26 px lines (the `TextView` default; a mod
       cannot change it). Code fences are 12 px rounded boxes (`raised`,
       1 px border, Menlo 13 px, 21 px lines: one selectable `TextView` paragraph, so a drag selects across lines; right-click a box: Copy code, the box as written). Tables are 12 px rounded frames: a `raised` header
       row, 1 px lines between rows, columns sized to their content.
     - Tool calls: a row of 28 px round chips ("Ran 3 commands", an icon per kind: terminal, doc,
       search, tool), each with ▾. A spinner while a call runs.
     - A pending call: a 28 px chip "Running · <what>" with a spinner.
     - Separators and footers in 11.5 px dim text.
     - A round 34 px ↓ button at the bottom center while you read older messages.
     - "Loading earlier messages" in a small capsule under the bar while older rows load.
   - **Reply box** under the chat, at most 800 px wide: a row of 22 px round tags (model, effort,
     context, cost, folder, branch, agent; a warning tag is orange), then a 16 px rounded `raised`
     box with a one-line text area ("Reply to the agent"), + to attach files on the left (macOS only), the
     branch, and a round 28 px send button (accent when there is text). File chips above the text.
   - **Card** between the chat and the reply box, at most 800 px, 14 px corners, `raised`, 14 px
     padding, an orange 8 px dot before the title.
     - Approval: the title (the prompt's own, for example "Bash command"; else "<tool> wants to
       run"), the command in Menlo 12.5 px on `background`
       (at most 140 px, scrolls), then **1 Allow once** (accent) and **2 Deny**.
     - Question: "Question 1 of N" with dots, the question, options as rows with a round (one
       choice) or square (several) mark, "Recommended" in accent, a number hint per option, an
       "Or type your own answer" row, then "1-9 picks · Enter goes on" on the left and Back,
       Next or **Send answer** on the right.
   - **Needs you**: a 340 px list on the left ("Needs you · N", 52 px rows: the program icon,
     the name, "<space> · waits for you", an orange dot) and the picked agent on the right (name in
     18 px, its title, its card, an **Open chat** button). With none: a green check, "All clear",
     "No agent waits for you."
   - **Overview**: at most 1220 px wide. A greeting ("Good morning", 26 px), "N tabs · N working ·
     N need you", and a "Group by Status | Workspace" switch. Then groups of 64 px cards (1 to 3
     columns, at least 300 px each, 12 px gaps): a status mark, the tab label (14 px semibold), how
     long ago it changed ("13m"), and the space and agent in 12 px muted. With the setting Usage on
     and a reading: a row of 44 px cards between the header and the groups, one for each account
     (Claude Code, Codex): the two rings (22 px) on the left; the name and "5h 15% left · 7d 81% left"
     on the right (" · old" for a reading older than 10 minutes).
   - **Flockbook settings**: not a screen but a dialog over the window, as Herdr's own Settings
     (`openOverlay` `kind: "dialog"`, 760 px × 0.8 of the window, Herdr's frame: rounded corners,
     shadow, the window dimmed behind it). Esc, a click beside it, or its close button (28 px, top
     right) closes it; opening it again replaces it. The sidebar's Flockbook row, ⌘⇧, and the tab
     menu's "choose Ask in Flockbook settings first…" open it. Laid out as Herdr's Settings: a 196 px
     sidebar on the left (a `border` line on its right) with "Flockbook" (18 px semibold), one 34 px row a
     section with its icon (the chosen one `selected`), and "Saved in <file>. Changes apply at once." (11 px
     `dim`) at the bottom; on the right the close button and the section, which scrolls by itself: UPPERCASE
     11.5 px `muted` headings, then one row per setting (the name in 13.5 px, a line on what it does in
     12 px muted, and on the right a two-choice switch: 26 px choices in a `chrome` frame, the chosen
     one `selected` and semibold), a `border` line under each row. **General**: CHAT, **Status row**
     Show | Hide; OTHER MACHINES, **Helper on other machines** Ask | Never. **Phone page**: PHONE PAGE,
     **Phone page** Off | On. **Updates**: UPDATES, **Check for updates** On | Off, and the update line with
     the command written out (Menlo 11.5 px) when one is out. It opens on General. A box with a `blocked`
     border above any section when config.json is not JSON.
     Phone page: the row "Read your agents on your phone, through Tailscale." with Off | On, then a status
     dot and line when there is something to say (Running in `done`, a problem in `blocked`; nothing when
     Off). SET UP: four steps, each a 20 px round mark (a `done` check when done; its number in `accent`
     for the step to do now; `dim` and no text for a later one): 1 **Tailscale on this computer** (done:
     "Signed in as <login>."; not: the helper's reason, Get Tailscale, which opens tailscale.com/download,
     and the SERVE.md address with Copy link), 2 **Phone page on** (off: turn it on with the switch above;
     stopped or failed: turn it Off, then On; by hand: the helper's line; Linux adds `loginctl
     enable-linger`), 3 **Tailscale Serve set** (the one `tailscale serve` command with Copy,
     `--https=8443` when 443 is another service's with a `muted` line that says so; the status is asked
     every 3 s until Serve is set), 4 **Open it on your phone** (install Tailscale and sign in as the
     login; a 140 px QR code on a white 8 px box beside the address with Copy; "Can't open it?" help).
     OPTIONS, with Tailscale: a **Tailscale login** row (its line names the login in use; on the right a
     260 × 30 px field in a `background` frame with a `border` line, 12 px text, placeholder "Default: this
     machine's Tailscale login"; empty: the login found) and **Read-only** Off | On.
   - **Tab panes**: a split tab, or a tab with a shell, shows its own panes (a 56 px top bar
     above them, 8 px padding, 6 px gaps, 8 px corners, 1 px border, `muted` border on focus).

Status marks: working is a 13 px spinner (`working` color: a quarter arc over a faint fixed ring, one turn
per 900 ms, as Herdr's own); done is a check
(`done`); blocked is a 9 px dot (`blocked`); idle is a 12 px empty ring (`dim`).

**Resources** (a link button in the tools capsule, right of the terminal button, with the tooltip
"Resources (⌘⇧R)"; only with a helper that has `resources`, and an agent in the tab). The button is
`selected` with `accent` text while its window is open; a badge (`accent`, 15 px, 9.5 px semibold, top 2
right 1) counts the resources newer than you last saw. ⌘⇧R or the button opens or closes a frameless
window 12 px from the right edge under the bar (y 60). The chat never moves for it: its reading column, input and
cards keep their place and width. The window takes the room right of the reading column less 24 px (left) and
12 px (right), 260 to 320 px wide; with less than 260 px there, it is 320 px wide over the chat. It is one
height for any list (empty, short, long, every group folded): from y 60 to 12 px above the chat input (the input's
measured height; before it is measured, 160 px). It is opened again (the new one first, then the old one closed) when
the window's size moves it or changes its height by 8 px or more (smaller: not while the pointer is on it). It cannot be dragged. Under 720 px, a drawer down the right side,
from the top to 12 px above the chat input. A click beside it does not close it;
Esc, its × and ⌘⇧R do. Inside: a 46 px header ("Resources", 13 px 600; a "This agent" chip; ×), groups
**Markdown** (.md), **Web pages** (.html, .htm), **PDFs**, **Images** (.png, .svg), **Other docs** (any other file the
agent named; by the extension, any case), **Artifacts**, **PRs & CI**, **Commands**, **Links** (local servers too), each
with its count; a group with nothing in it is not shown. A doc's icon is its group's (doc, globe, file-text, image). A click on a
group's title (a chevron on its left: down open, right folded) folds it, for every agent and over a restart; a folded
group keeps its count and draws no rows. A group draws 30 rows, then "Show N more" (12 px muted; a click shows the
rest until the agent changes); the window's height counts only the rows drawn. One row per
resource: a 22 px icon square, the title (13 px 550), the time since its last mention ("4m"), and a
second line (11.5 px muted; a doc's folder and a command in mono). New since you last opened it: a 6 px `accent` dot
on the left. A doc that is not there: dim and struck through, its icon half clear, "· File not found";
a click on it does nothing but say why. Hovering a row shows **Show in chat** (the chat scrolls to the
reply that mentioned it, when loaded; a speech-bubble icon), **Copy** (a copy icon; not on a command) and
**Remove from list** (an eye-off icon). A click on a command copies it (never runs it) and says "Copied.";
a one-line shell command in a fenced block of a reply is one (docs/protocol.md `res`). A click opens a web address in
the browser, or a doc (md, html, htm, pdf, png, svg; there now; an agent on this computer) with
`open` (`xdg-open` off macOS). The header's count: "N items · M removed". Empty: "No resources yet" and "Docs,
artifacts and links the agent mentions in its replies show up here." (only once all of the log is read). A long Claude Code or Codex log
read the first time comes in parts, newest first (`--chunk` 8 MiB, as the Mac app; other agents' logs are read
whole): until the first part is in, a spinner and "Reading this chat…" (with "Loading earlier… N%" once a part found
nothing yet); then the items found so far (they can be clicked, folded and opened) and, at the end
of the list, a small spinner and "Loading earlier… 35%" (bytes read of the log, rounded down) until the last part. While a part is read, a poll waits up to 60 s (PART_MS) before it asks
again (15 s otherwise). An
older part's items are never new (no dot, no badge). No log: "Can't find this chat's log"; a log that cannot be read
(and no list yet): "Can't read this chat's log".

## How it behaves

- **Tabs**: click a pill to show that tab. A tab with one agent shows the chat; a split tab or a
  shell shows its panes. Right-click a pill: Rename…, Move left, Move right, Open terminal,
  Show chat or Show panes, Split right, Split down, Put away, Close tab. Drag a pill to move its
  tab: a line shows where it goes, and the release moves it there. Dragging out of the bar
  cancels (the tab stays), and so does another mouse button. Esc does not cancel: the bar does
  not take the keyboard from the chat or the terminal.
- **Chat**: opens at the newest message and follows new ones. Scrolling up stops following; the ↓
  button goes back to the end. Older messages load only when you scroll up past the first row.
  A click on a tool chip opens its calls (name, summary, a check, a spinner, or "failed").
  Another agent's chat fades in.
- **Reply**: Enter sends (the text area's submit). Drop files on the chat or click + (the
  macOS file dialog; on Linux and Windows there is no +, since a mod has no file picker) to attach them. ⌘V (Ctrl+V on Linux): files copied in Finder or a file manager are attached; else
  plain text is typed (also when a picture comes with it, as from Excel, Numbers or Word); else an image (a
  screenshot, a browser's Copy Image) is attached as a PNG.
  If the text did not go out, it stays in the box with a red note. "Sent. The agent did not
  confirm it yet." when the core did not answer in time.
  A sent message stands under the list at once, as a dim bubble with "Sending…", "Sent" or "Queued · the agent reads
  it when it gets there" (the agent's own queue, asked of the helper every 4 s while a message waits; Claude Code,
  Codex and Grok Build), until the log has it. Commands ("/compact", "!ls") show no bubble.
  ↑ in an empty box brings back your messages of this conversation, newest first; ↓ comes forward.
  Unsent text and files are kept in `<herdr-app home>/flockbook/drafts.json`, under the conversation's log, for 14
  days: after a restart they come back there, never in another conversation.
- **Stop**: while a Claude Code, Codex, pi or omp agent works, a "Stop" pill left of the send button, or ⌘., stops the
  turn (the helper presses Escape once, only when it still is that agent and it still works). "Stopping…" until it has.
- **The next agent**: with agents waiting that are not on screen, in any workspace, the tools capsule starts with a
  `blocked` dot and "N waiting". A click or ⌘J goes to the next one; with none waiting, to the next that is done.
- **Needs you by keyboard**: ↑ ↓ choose, 1-9 answer, Enter sends a question's answer or opens the chat of an approval.
  Answered, the next one takes its place; keys pressed in the first half second are not taken for it.
- **Approval card**: 1 allows once, 2 denies (with the card focused). After an answer the buttons
  turn off and the card says "Answer sent. Waiting for the agent." until the prompt leaves.
  "It changed on screen. Here is what it shows now." when the prompt on screen is another one.
- **Question card**: 1-9 picks an option (a one-choice pick moves on); the number after the
  options moves the keyboard into the own-answer box; Enter goes on or sends. With more questions
  behind the first: **Show all N questions** reads them all from the agent's picker.
- **Flockbook settings** (the Flockbook row, or ⌘⇧,): saved in `<herdr-app home>/flockbook/config.json`
  as `{"check_updates": true, "status_row": "show", "remote_helper": "ask"}`. The install never
  creates the file; a missing file or key is the default, and so is a value that is not one of the
  choices. A file that is not JSON is the defaults too: the dialog says so, and its switches do
  nothing until the file is fixed or removed (it is never overwritten). A change keeps the other keys,
  is written against the text just read (someone else's change is read again, not lost), and every
  view shows it at once. The file is read again each minute and when the dialog opens.
  - **Check for updates** On: the mod asks the helper (`update-check`) at most once an hour; the
    helper asks GitHub at most once a day. A newer release shows the update line; **Copy install
    command** puts the one-line install on the clipboard; **Not now** hides it until a newer one.
    Nothing shows when it is current, offline, or on any error. Off: nothing is asked.
  - **Status row** Hide: no tags (model, context, cost, folder, branch) above the reply box (the branch beside the send button stays).
  - **Helper on other machines** Never: for a tab on another machine the chat says, in one line,
    "Flockbook does not run its helper on other machines. To change it: Flockbook settings, Helper
    on other machines: Ask." No install card; the tab menu has "Remove helper: choose Ask in Flockbook
    settings first…" (it opens them) in place of Remove helper; and the helper
    itself refuses every command for a terminal there and `helper install` / `remove` (`remote-off`). To remove a helper that is
    already there, choose Ask first.
  - **Usage** On (the default): at most once a minute, and only while the top bar is on screen, the mod
    asks the helper (`quota`) what is left of the Claude Code and Codex limits. Only numbers the
    provider itself reports, read from files on this computer (Claude Code: the records of
    Flockbook's status line wrapper; Codex: its own logs); nothing is estimated from tokens and
    nothing is sent. The row's text lists each account found and why one has no reading. Off: the
    helper is not asked (and refuses, `quota-off`), no rings, no Overview row, no notice.
    **Low usage notice** On (the default; the row shows only while Usage is on): one notice when 20%,
    10% and 5% of a limit is left ("Claude Code: 18% of the 5h limit left", "It starts again in
    2h."), once for each level until that window starts again; none for an old reading. After a
    restart of Herdr app a level already told can be told once more. Keys: `quota`, `quota_notice`
    (`"on"` / `"off"`).
  - **Command palette** On (the default): ⌘K (`flockbook.palette`) opens a 600 × 430 px dialog: a
    38 px field ("Jump to a tab, a workspace, a pull request or a command"), then 34 px rows, nine
    at a time around the chosen one: every tab of every workspace that is not put away (its status
    mark, its label, "workspace · agent"; the ones that wait first, then the ones shown last, the one on screen at
    the end), the workspaces, what the shown agent pointed to (the
    Resources list without the commands it ran, newest first, at most 60: read from the helper when
    the dialog opens), and the Flockbook commands with their keys (Needs you, Overview, Resources,
    Agent's terminal, the sidebar, Find in chat, Flockbook settings, text size, Usage left, New
    tab, New workspace, Herdr settings). Typing narrows the list: every typed letter must be in the
    row's text in order; a match at the start of a word and letters side by side rank higher, the
    title before the small line. Up and Down move (they wrap), Enter or a click goes and closes,
    Esc or ⌘K again closes. Off (`"palette": "off"`): ⌘K does nothing in Flockbook; the key itself
    stays bound in keys.json until its line is taken out.
  - **History** On (the default): a sidebar row and ⌘⇧H (`flockbook.history`) show the History
    screen, the fourth one in the `screen` stack. Left, 340 px: "History" with the count, a search
    field (every typed word must be in the title, the folder, the id or the agent's name), "All
    folders" / "This folder" (the shown workspace's folder), then 52 px rows by day ("Today",
    "Yesterday", "Mon 12 Jan"): the title (the start of the first message) with the time, and
    "agent · folder". Right: the picked conversation (the first one until a row is clicked): its
    title, "agent · folder · day time", the buttons **Resume in a new tab** (`tab.new` with the
    conversation's `folder` and the agent's own resume command as `argv`, then the chat screen),
    **Fork** (Claude Code only: a new conversation from this one) and **Copy ID**, then its last 60
    messages, read only ("You" on a raised bubble, the agent's plain). The list is read from the
    helper (`history`) only while the screen shows, again each 30 s; the messages (`history-show`)
    once for each pick. The command palette lists the newest 40 as "History · folder"; a pick shows
    that one here. Off (`"history": "off"`): no sidebar row, ⌘⇧H does nothing, the helper is not
    asked (and refuses, `history-off`).
  - **PR status** On (the default): in the Resources window, a pull request's small line is what
    GitHub says: a 7 px mark (red: something is wrong; working colour: something runs or waits;
    done colour: all well) and the words, joined by " · " ("Draft" / "Merged" / "Closed", "2 checks
    failing" / "1 check running" / "Checks pass", "Approved" / "Changes requested" / "Review needed", "3
    unresolved", "Conflicts"), after the number ("#12"), with a chevron. A click on that line shows the details in place: the
    a sentence for each state that needs one (a draft, conflicts, who asked for changes, checks still
    running), the failing checks, the unresolved review comments (file:line, who, the first line), and, when
    something waits, **Hand to agent**: it puts a text that says what is wrong in the reply box of
    the shown agent, after what is typed there, and sends nothing. The helper (`pr-status`) is
    asked only while the window shows a pull request: the newest 8, one at a time, each at most
    once a minute, on the agent's machine. A failure keeps the last answer; with none, the row's
    small line ends with the reason ("gh is not installed"). Off (`"pr_status": "off"`): the rows
    are as before and `gh` is never run.
  - **Phone page** On: the helper (`phone on`) writes the phone page's user service (a launchd agent
    on macOS, a systemd user unit on Linux, from `serve --print`, marked as Flockbook's) and loads
    it, so it keeps running after Herdr app quits and starts at login. Off stops it and removes that
    one file. A service set up by hand (SERVE.md) has no marker: the section says so and leaves it.
    No Tailscale: On cannot be picked. The login and Read-only apply at once (the service is written
    again). The port is config.json `phone_port` (8787), not in the dialog: for a port already taken.
    Flockbook never changes Tailscale settings; it shows the Serve command. An install that replaces
    the helper restarts this service. While the dialog is open it asks the helper again every 10 s.
- **Sidebar**: ⌘B or the sidebar button shows and hides it. With it hidden, the pointer at the
  window's left 4 px slides it out as a floating panel (260 px wide, 8 px from the edges, 14 px
  corners, a large shadow), which closes when the pointer leaves it, on Esc or a click beside it.
  Right-click a space: New tab here, Rename…, Close workspace….
- **Agent's terminal**: ⌃` or the terminal button opens the agent's real terminal in a floating
  window (70% of the window, 16 px corners) with a 42 px title bar (a terminal chip, the name,
  "Terminal", a round close button). ⌃` again closes it.
- **Keys** (while this layout shows): ⌘T new tab, ⌘W close tab, ⌘⇧N new space, ⌘1-⌘9 a tab,
  ⌘⇧[ / ⌘⇧] or ⌃Tab / ⌃⇧Tab the tab before or after, ⌘⌥↑ / ⌘⌥↓ the space before or after,
  ⌘⌃⇧← / ⌘⌃⇧→ move the tab, ⌘K the command palette, ⌘J the next agent that needs you, ⌘. stop the turn, ⌘⇧I Needs you, ⌘⇧\ Overview, ⌘⇧H History, ⌘B sidebar, ⌃` terminal,
  ⌘= / ⌘- / ⌘0 zoom, ⌘, settings, ⌘⇧, Flockbook settings, ⌘/ help. In the Flockbook settings,
  Tab moves through the sections, then the choices, and Enter or Space picks one.

## Built from

- **Layout** `layouts/flockbook.json`: a `row` (`titlebar: "none"`, `traffic_lights: [18, 22]`,
  background `canvas`, theme light `flockbook-light` / dark `flockbook`) with:
  - `sidebar`: a `column`, 250 px (min 220, max 320), `hidden`, `chrome`, a 1 px divider, holding
    one block `side`.
  - `work`: a `column` holding the block `top` (56 px, `window_drag`, the only one) above the
    `stack` `screen` (active `chat`) with the blocks `chat`, `needs`, `overview`, `history` and the `column`
    `tab` holding `tab-panes` (`content: {tab: "active", pane: {gap 6, radius 8, border 1 border, focus 1 muted}}`,
    padding 8).
  - The ids `sidebar`, `screen`, `chat` and `tab` are what the mod switches.
- **Mod** `mods/flockbook/` (`mod.json`: `place: "none"`): one mod, one view per block, picked
  by `props.view`: `side`, `chat`, `needs`, `overview`, `history`, `top`; overlays use `settings` (the Flockbook
  settings dialog), `termbar` (the terminal window's bar), `menu` (right-click menus), `resources` (the Resources window) and `side` with `peek: true` (the floating sidebar).
  All views are in one folder because a mod cannot import another mod's files.
- **Shared state** (`shared` / `setShared`): `flockbook.agent` (the agent shown),
  `flockbook.screen` (the shown screen; an old `settings` shows the chat), `flockbook.settings` (the
  open settings dialog), `flockbook.sidebar`, `flockbook.sidebar.peek`,
  `flockbook.terminal`, `flockbook.window.height`, `flockbook.command`, `flockbook.overview.group`,
  `flockbook.config` (the settings file, parsed), `flockbook.update` and `flockbook.update.at` (the
  last update line, and when the mod asked). Resources: `flockbook.res.data` ({terminal, cursor, count, at, error, v}: small, what
  changed last; `v` goes up at each change so every copy draws again; `error` "old"/"missing": the helper on its machine
  cannot list them, "nohelper": no helper on this computer, "nolog"/"unreadable": no log, or one that cannot be read; the entry in memory has `loading`
  {read, size} while a load in parts goes on); the lists themselves are in memory, the last 8 agents, not persisted, so after a restart the first ask
  is a full read), `flockbook.res.collapsed` (the ids of the folded groups), `flockbook.res.on` (the helper has the command), `flockbook.res.open`
  and `flockbook.res.run` (the open window and the app run it was opened in: an id left from before a restart is not open),
  `flockbook.res.scope` ("agent"), `flockbook.res.seen.<t>` (the newest `last_ts` seen in the window; the first
  look at an agent sets it to its newest, so an old conversation has no badge), `flockbook.res.removed.<t>`
  ([{id, last_ts}] taken off the list; one mentioned again later, with a newer `last_ts`, comes back; a bare id
  stays removed), `flockbook.res.jump` ({terminal, row, at}: the chat scrolls to that row once),
  `flockbook.window.width`, `flockbook.sidebar.width`.
- **herdr functions**: `spaces`, `agents`, `panes`, `focused`, `theme`, `layout`, `window`,
  `settings`, `props`, `run`, `nextCommand`, `setAgentOrder`, `openOverlay`, `closeOverlay`,
  `exec`, `appHome`, `home`, `readTextFile`, `writeTextFile` (its own files in `flockbook/`: config.json, drafts.json, history-pins.json, glance-marks.json).
- **Commands it runs**: `layout.select {stack: "screen", child}`, `layout.show` / `layout.hide
  {id: "sidebar"}`, `tab.select`, `tab.close`, `tab.move`, `tab.rename`, `tab.settle`, `tab.new`,
  `pane.split`, `space.select`, `space.new`, `space.rename`, `space.close`, `agent.focus`,
  `app.settings`. Its own key commands: `flockbook.terminal`, `flockbook.needs`,
  `flockbook.sidebar`, `flockbook.overview`, `flockbook.settings`, `flockbook.move-left`,
  `flockbook.move-right`, `flockbook.resources` (⌘⇧R), `flockbook.next` (⌘J), `flockbook.stop` (⌘.).
- **Shipped mods**: `new-menu` (the + popup, 250 × 512).
- **Programs**:
  - `flockbook-modfeed`, a helper program at `<herdr-app home>/flockbook/bin/flockbook-modfeed`
    (make it executable). The gallery copies only `layouts/` and `mods/`, so get the helper on its
    own: the release's one-line install
    (`curl -fsSL https://github.com/minchenlee/flockbook/releases/latest/download/install.sh | sh`; on Windows
    `powershell -c "irm https://github.com/minchenlee/flockbook/releases/latest/download/install.ps1 | iex"`)
    or the zip's `./install.sh` puts it there. The zip `Flockbook-herdr-mod-<version>.zip` at
    <https://github.com/minchenlee/flockbook/releases> has it for macOS (`bin/`, signed universal) and
    Linux (`remote/<target>/`); or build it from that repo with
    `(cd xplat && cargo build --release -p flockbook-modfeed)`. It reads each agent's session log
    (`~/.claude/projects/`, `~/.codex/sessions/`, `~/.grok/sessions/`, `~/.cursor/projects/`,
    `~/.pi/agent/sessions/`, `~/.gemini/antigravity-cli/`) and talks to herdr-core (`hc`) to read
    screens and send keys and text. Commands: `feed`, `status`, `card`, `approve`, `answer`,
    `send`, `paste-image`, `helper`, `update-check`, one per `exec`, JSON Lines back
    (`herdr-app/docs/protocol.md` in that repo). Every call ends with `--home <herdr-app home>`, so
    the helper follows the same config.json. It keeps `<herdr-app home>/flockbook/cache.json`, `answered/` beside it, and pastes in
    `<herdr-app home>/flockbook/paste/`.
  - `osascript`, for the file dialog (macOS only; the + button shows only when `window().platform` is `macos`).
  - It reads `<herdr-app home>/layouts/.state/flockbook.json` once, for whether the sidebar was open.
- **Themes** `themes/flockbook.json`, `flockbook-light.json`, `flockbook-mac.json`,
  `flockbook-mac-light.json`.
- **Keys** `keys.json`: one `layout:flockbook` section.
- **Art** `mods/flockbook/icons/`: arrow-down, bell, branch, check, close, doc, folder, gear, grid,
  plus, search, send, sidebar, sliders, spinner, split, terminal, tool (16 × 16 SVG, 1.8 px round strokes, `currentColor`).
  From Lucide (lucide-static 1.79.0): copy, eye-off, message (`message-square-text`), the Resources row actions, and
  chevron-right, chevron-down (a Resources group's title), globe, file-text, image (the Resources doc groups' rows). They keep
  Lucide's 24 × 24 grid with 2.2 px strokes (as thin as 1.5 px on 16) and a license line at the top of each file.
  Lucide is under the ISC License: Copyright (c) 2026 Lucide Icons and Contributors. Permission to use, copy, modify,
  and/or distribute this software for any purpose with or without fee is hereby granted, provided that the above
  copyright notice and this permission notice appear in all copies. THE SOFTWARE IS PROVIDED "AS IS" AND THE AUTHOR
  DISCLAIMS ALL WARRANTIES WITH REGARD TO THIS SOFTWARE INCLUDING ALL IMPLIED WARRANTIES OF MERCHANTABILITY AND
  FITNESS. IN NO EVENT SHALL THE AUTHOR BE LIABLE FOR ANY SPECIAL, DIRECT, INDIRECT, OR CONSEQUENTIAL DAMAGES OR ANY
  DAMAGES WHATSOEVER RESULTING FROM LOSS OF USE, DATA OR PROFITS, WHETHER IN AN ACTION OF CONTRACT, NEGLIGENCE OR
  OTHER TORTIOUS ACTION, ARISING OUT OF OR IN CONNECTION WITH THE USE OR PERFORMANCE OF THIS SOFTWARE.

## Watch out

- The mod alone draws nothing, and the layout alone shows empty blocks. Copy both, and the themes
  the layout names.
- Without the helper, the chat says "The Flockbook helper is missing. Install it with this command in a
  terminal:", the one-line install in a box, and **Copy install command**. Every other view still works.
- Tell the person before adding it: the mod runs programs (`exec` of the helper and `osascript`;
  the helper runs `hc` and sends keys and text to agents' terminals, only on a press or a key), and
  reads files outside its folder: the agents' session logs (`~/.claude/projects/`,
  `~/.codex/sessions/` and the others under Programs) and `<herdr-app home>/layouts/.state/`.
- It reaches the network once a day: the helper asks `api.github.com` for the latest Flockbook
  release (curl, 5 s at most) and keeps the answer in `<herdr-app home>/flockbook/update-check.json`.
  To turn it off: Flockbook settings, Check for updates: Off, or `{"check_updates": false}` in
  `<herdr-app home>/flockbook/config.json`. Off, it asks nothing. A helper built from source has no
  release version and never asks. Nothing else goes on the network.
- Do not add a `mod:flockbook` section to `keys.json`: with one, no key worked.
- ⌘V in the reply box: the text box's own paste runs before any `on_key_down`, so a key handler never
  sees it, and a Finder copy (file names as text) came in as names. The mod binds `secondary-v` with
  `cx.bind_keys` under its own key context (`FlockbookComposer > Input`), asks `paste-image` first
  (files, then plain text, then an image), and types the text itself when nothing is attached.
- `layout()` is the live tree (a stack's `active`, a node's `hidden`; the file keeps what it said). The
  mod still keeps the shown screen and the sidebar state in shared state, and selects the screen outright.
- A view asks the helper only while it is on screen: the window up, and its block on the layout's
  shown path, in whatever layout holds it (state.js `viewOnScreen`). The chat's feed, status, cards and
  glance and the Needs you card wait; the Resources badge is asked by the bar (`top`) alone. Coming back
  to the chat reads at once and opens at the end; the window brought back reads at once too, keeps the
  place you were reading, and counts for Since you left. Show in chat is taken once the chat is on screen
  and has read since.
- A mouse move carries no button state and arrives only over the element under the pointer, so
  a release outside the bar is never seen. The tab drag ends when the pointer leaves the bar.
- Each screen draws its own top bar, so each copy runs the bar's work. Two copies can get one key
  command: the first acts, and the others skip it within 150 ms (`flockbook.command`).
- The chat is a `v_virtual_list` with guessed heights (16 px text, 26 px lines, the `TextView`
  default that a mod cannot change; wide letters counted as 16 px, the rest 0.5 × 16, one
  letter of width kept free), because `list` cannot be scrolled from code and the chat
  must open at the end. A guess too low cuts a row; guesses lean high.
- A code box's `TextView` keeps leading spaces only as no-break spaces (markdown drops plain ones), so text
  selected and copied with ⌘C has no-break spaces in its indent. Copy code (right-click) copies the source.
- A virtual list row takes no handlers, and `on_item_click` gives no position: a button inside a row cannot
  be told from a press on the text. `on_item_secondary_click` gives the press against the row; the chat finds
  the code box under it from the same estimate as the row heights.
- `TextView.markdown` takes no style and draws code and tables square. Split the text into blocks
  and draw fences and tables yourself. A `TextView` in a flexible cell keeps its one-line width
  and spills out: give table cells a fixed width.
- `openOverlay` with `at: "pointer"` uses a pointer position that is not updated while the pointer
  is over an overlay window. The floating sidebar opens its menus at the press's own position.
- A popup sizes to its content and ignores a height. The floating sidebar is a frameless `window`
  overlay sized from the window height the views note.
- Keys go out only on a press or a key, never on a timer. The helper checks the screen again right
  before every key: a prompt that changed sends nothing. One approval goes out once per prompt.
  A reply goes only to the agent and conversation the chat showed.
- Esc goes to the terminal in the terminal window, so its title bar has the close button.
- Built and tried on macOS only. The helper needs herdr-core running; agents it reads: Claude
  Code, Codex, Grok Build, Cursor, pi, Antigravity CLI.

## Done when

- `<herdr-app home>/flockbook/bin/flockbook-modfeed version` prints a JSON line with `"protocol"`.
- `herdr-app check mods/flockbook` passes, and `layout.switch {"name": "flockbook"}` shows the bar
  with one pill per tab of the shown space, each with its status mark.
- A tab with a Claude Code agent shows its conversation, at the newest message, and a new reply
  from the agent appears without a click.
- A reply with a code fence and a table shows a rounded code box and a rounded table whose text
  stays inside its cells.
- Typing in the reply box and pressing Enter puts the text into the agent's terminal.
- ⌘V in the reply box after copying a file in Finder attaches the file (no name typed); after a
  screenshot to the clipboard it attaches a PNG; after copying text it types the text at the cursor.
- A Claude permission prompt shows the approval card with the same command; 1 allows it once, and
  the buttons turn off until the prompt leaves.
- A question picker shows the question card; picking and Send answer answers it in the terminal.
- ⌘⇧I shows Needs you with the waiting agents; ⌘⇧\ shows Overview with every tab.
- With the sidebar hidden, moving the pointer to the window's left edge slides out the floating
  sidebar, and it closes when the pointer leaves it.
- ⌃` opens the agent's terminal window; ⌃` again closes it.
- Dragging a pill onto another pill moves that tab there, also with the bar scrolled; dragging it
  out of the bar and releasing moves nothing.
- Dragging a workspace row onto another row moves that workspace there, in the docked and the
  floating sidebar; dragging it out of the list and releasing moves nothing.
