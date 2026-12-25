# Mod ↔ sidecar protocol (version 1)

The Flockbook mod draws the screens. A sidecar program reads the agents' session logs and talks to
herdr-core. This file is the contract between them. Any sidecar that prints these lines works with
the mod, whatever language it is written in (the one in the Flockbook repo is Rust,
`xplat/flockbook-modfeed`).

## Rules

- The mod runs one command per call with herdr-app's `exec(path, args)`. The sidecar answers and exits.
  `exec` allows 30 s and 8 MiB of output.
- The answer is **JSON Lines** on stdout: one JSON object per line, UTF-8, `\n` after each line.
- Every object has a `type`. The mod ignores types and fields it does not know.
- Line 1 is always `header`. The last line is always `end`.
- A known failure is an `error` line, then `end` with `"ok": false`. The exit code is 0.
  A non-zero exit code, or output without `header` and `end`, means the sidecar itself broke.
- The sidecar picks herdr-core the way the app does: `HC_SOCKET`, else `HC_SESSION`
  (the default session when unset). It inherits these from herdr-app's environment.
- Times are milliseconds since 1970 (`ts`). Text fields are cut at 20 000 characters, with a trailing `…`.
- The sidecar keeps no process between calls. It may keep a cache file (`--cache`).

## Finding the sidecar

1. The mod looks for `<herdr-app home>/flockbook/bin/flockbook-modfeed` (`appHome()` in the mod).
2. It runs `version`. It uses the sidecar only when `header.protocol` is `1`.
3. Missing sidecar, or another protocol number: the chat view says so and shows no conversation.
   The tab bar, sidebar and "Needs you" screen still work (they read herdr-app's own data).

**Reserved for a later release:** the mod folder will carry `sidecar.json`:

```json
{ "protocol": 1, "version": "0.1.0",
  "assets": [ { "os": "macos", "arch": "arm64", "url": "https://…/flockbook-modfeed-macos-arm64", "sha256": "…" } ] }
```

On first start, with no sidecar in `flockbook/bin/`, the mod downloads the asset for this machine
into `flockbook/bin/.download`, checks its SHA-256, makes it executable, then renames it to
`flockbook-modfeed`. A wrong checksum deletes the download and shows an error. Version 1 of the mod
does not download; `install-isolated.sh` copies the sidecar in.

## Commands

| Command | Arguments | Lines after `header` |
|---|---|---|
| `version` | — | `version` |
| `feed` | `--terminal <addr>` `[--cursor <c>]` `[--cache <file>]` `[--pictures]` | `log`, then `unchanged`, or `splice` and `row`s |
| `search` | `--terminal <addr> --q <text>` `[--before <offset> --path <log>]` `[--bytes <n>]` `[--limit <n>]` `[--cache <file>]` (Rust sidecar only); `--ready` instead of `--q`: no hits, but the next search in this log is quick | `hit`s, newest first; `end` has `path`, `before`, `size`, `hits`, `more`, `capped` |
| `status` | `--terminal <addr>` `[--cache <file>]` | `status` |
| `card` | `--terminal <addr>` `[--answers <json>]` `[--cache <file>]` | `card` |
| `approve` | `--terminal <addr> --request <id> --allow\|--deny` `[--cache <file>]` | `done` |
| `answer` | `--terminal <addr> --request <id> --answers <json>` `[--cache <file>]` | `done` |
| `send` | `--terminal <addr> --text <s>` `[--file <path>]…` `[--expect-kind <agent>]` `[--expect-path <log>]` `[--cache <file>]` | `done` (`changed` when the terminal now runs another agent or conversation than the expected one; nothing is sent. Its message says "new conversation" when the same agent process wrote the expected log, e.g. after `/clear`. With `--cache` the log is looked up again and written to the cache, so the next `feed` reads it) |
| `interrupt` | `--terminal <addr>` `[--expect-kind <agent>]` `[--expect-path <log>]` `[--cache <file>]` (Rust sidecar only) | `done`: `sent`, `not-working`, `unsupported`, `changed`, `no-identity`, `unconfirmed` or `failed`. Presses Escape once, for Claude Code, Codex, pi and omp, and only while the agent works (read again right before the key) |
| `queue` | `--terminal <addr>` `[--cache <file>]` (Rust sidecar only; `serve` and other machines) | `queued` |
| `commands` | `--terminal <addr>` `[--cache <file>]` (Rust sidecar only) | `commands` |
| `glance` | `[--cache <file>]` (Rust sidecar only) | one `glance` per agent on this machine |
| `summary` | `--terminal <addr> [--cache <file>]` (Rust sidecar only) | `summary`, only with the setting `summaries` on |
| `summary-models` | `--by <claude\|codex\|pi>` (Rust sidecar only) | `models` |
| `summary-usage` | `--cache <file> [--since <ms>]…` (Rust sidecar only) | one `summary-usage` per `--since` |
| `quota` | (Rust sidecar only; this machine) | one `quota` per agent program found here, only with the setting `quota` on |
| `history` | `[--folder <cwd>] [--agent <claude\|codex>] [--limit <n>] [--query <words>] [--from <i> --scan <n>]` (Rust sidecar only; this machine) | one `session` per conversation, newest first, then `listed` (no query) or `scanned` (with `--scan`); only with the setting `history` on |
| `statusline` | `state\|on\|off` (Rust sidecar only; this machine) | one `statusline`; `on`/`off` change Claude Code's settings, on the person's click only |
| `history-show` | `--path <log> [--query <words>]` (Rust sidecar only; this machine) | `shown`, `info`, then one `turn` per message |
| `pr-status` | `--url <pull request>` `[--terminal <addr>]` (Rust sidecar only) | `pr`, only with the setting `pr_status` on |
| `resources` | `--terminal <addr>` `[--since <cursor>]` `[--cache <file>]` (Rust sidecar only) | one `res` per resource; `end` has `cursor` and `full` |
| `open-check` | `--path <file>` (Rust sidecar only; this machine) | `openable` |
| `picture` | `--log <file> --pic <json> --dir <folder>` and `--box <w>x<h>`, `--view` or `--full` (Rust sidecar only; this machine) | `picture` |
| `helper install` | `--machine <m> --sha256 <hex> [--cache <file>]` | `installed` |
| `helper remove` | `--machine <m> [--cache <file>]` | `removed` |
| `update-check` | `--home <herdr-app home>` `[--dismiss <x.y.z>]` (Rust sidecar only) | `update` |
| `phone status` / `on` / `off` | `--home <herdr-app home>` (Rust sidecar only) | `phone` |

`card`, `commands`, `glance`, `resources` and `open-check` only read; `picture` reads the log and writes only in its `--dir`. `approve`, `answer` and `interrupt` send keys to the agent; the mod runs them only when the
owner presses a button or a key, never on a timer. `send` types a message and presses Enter.

`<addr>` is the herdr-core terminal address (`t7`). The pane id form (`hc:t7`) also works.
`--cache` is a file the sidecar may read and write; the mod passes `<herdr-app home>/flockbook/cache.json`.
`--home <herdr-app home>`: every command takes it, and the mod always passes its `appHome()`, last; the last `--home`
counts, so a `--text` that says `--home` is not taken for it. The sidecar reads the
settings in `<home>/flockbook/config.json` from it (without it: the folder the sidecar is in, when that is
`<home>/flockbook/bin`). With `"remote_helper": "never"`, every command for a terminal on another machine, and
`helper install` and `remove`, stop with the error `remote-off` before anything runs there.

### Terminals on another machine (`m/t7`; Rust sidecar only)

The same helper runs on machine `m` with the same command and `--terminal t7`. First the sidecar
finds the platform there with `uname -sm` (`argv`). A machine without a helper target (Windows,
another CPU) gets `remote_helper_unsupported` and nothing else runs there. On Unix, hc `machine.exec`
gets `argv` `["sh", "-c", <fixed script>, "sh", <command>, <values>…]`: the fixed script runs
`"$HOME"/.local/share/flockbook/helper/<version>/flockbook-modfeed` (so the cwd of exec does not
matter), and the values are only in `"$@"`, so the shell never reads them: `--text` reaches the helper
exactly as given.
Its lines come back unchanged, so `header`, `end` and everything between are the helper's there.
The helper there keeps its own cache (`"$HOME"/.cache/flockbook/cache.json` there); this computer's
`--cache` is not passed on. `send --file`: the file is first put beside the terminal there (`terminal.put`) and the
text names that copy. Only one level: `a/b/t7` is `bad_terminal`.

The helper there must be this same version (`protocol` and `sidecar` both). It is never put on
another machine without the user's yes:

1. A command for `m/t7` answers `remote_helper_missing` (or `remote_helper_outdated`) with
   `install`: `{"machine","target","path","bytes","sha256","source"}`, or `null` when this
   Flockbook carries no helper for that platform.
2. The mod shows a card with the machine, the path there, the size and the sha256. `source`
   `"dev"` means the file is from `FLOCKBOOK_REMOTE_HELPERS` (a test or local build), not from the
   installed Flockbook: the card says so.
3. Only when the user presses Install: `helper install --machine m --sha256 <the card's sha256>`.
   The sidecar reads the file again, checks it against `SHA256SUMS` and that sha256, and writes it
   there in parts of at most 6 MiB with this run's own tag. Then one command there joins the parts,
   computes the sha256, and only when it matches makes the file runnable and moves it in place.
   When it does not match, the file is removed.
4. `helper remove --machine m` removes `~/.local/share/flockbook/helper` there (every version).
5. With `--cache <file>` the sidecar keeps `remote.json` beside that file: each machine's platform
   and "no helper there" for 60 s, and the local file's sha256 while its path, size and mtime stay
   the same. `helper install` and `remove` reset "no helper there". The install reads and checks the
   whole file again in any case.

The file comes from `<herdr-app home>/flockbook/remote/<target>/flockbook-modfeed`, with
`SHA256SUMS` in `remote/` (`<sha256>  <target>/flockbook-modfeed`, a leading `./` is fine) or in
`remote/<target>/`. A file that names the helper twice, or a sum that is not 64 hex digits, gives
`checksum`.
Targets: `x86_64-unknown-linux-musl`, `aarch64-unknown-linux-musl`, `universal-apple-darwin`.

## Lines

### `header` (every answer, line 1)

```json
{"cmd":"feed","protocol":1,"sidecar":"0.1.0","type":"header"}
```

| Field | Meaning |
|---|---|
| `protocol` | This document's version. Changes the mod must know about raise it. |
| `sidecar` | The sidecar's own version. |
| `cmd` | The command it ran. |

### `end` (every answer, last line)

```json
{"ms":38,"ok":true,"type":"end"}
```

`ok` is false after an `error` line. `ms`: time the command took.

### `error`

```json
{"code":"no-terminal","message":"no terminal t9 in herdr-core","type":"error"}
```

| `code` | Meaning |
|---|---|
| `usage` | Unknown command or missing argument. |
| `no-core` | herdr-core is not running. |
| `core` | herdr-core did not answer. |
| `no-terminal` | No terminal with that address. |
| `not-agent` | The terminal runs no agent (a plain shell). |
| `locate` | Finding the session log failed. |
| `read` | The log could not be read. |
| `bad_terminal` | Not a terminal address (`a/b/t7`, `/t7`). |
| `remote_helper_missing` | Machine `m` has no helper yet. `install`: what the install card shows, or `null`. |
| `remote_helper_outdated` | The helper there is another version. `remote`: its `protocol` and `sidecar`; `install` as above. |
| `remote_helper_unsupported` | No helper for that machine's platform (Windows, or another CPU). `message` says which. |
| `no-tailscale` | `phone on`: Tailscale is not installed, not running or not signed in. Nothing was written. |
| `by-hand` | `phone on` / `off`: the service file was set up by hand (no Flockbook marker). It was not changed. |
| `service` | `phone on`: launchctl or systemctl failed (bootstrap is tried a few times while launchd is still busy), or `id -u` failed; `message` says which and its output. |
| `bad-value` | `phone on`: the login (config.json `phone_user`) has spaces or control characters, or HC_SESSION / HC_SOCKET has a control character. Nothing was written. |
| `write` | `phone on` / `off`: the service file could not be written or removed; `message` says why. No `.new` file is left. |
| `remote-off` | The person chose Never for the helper on other machines (config.json `remote_helper`). Nothing ran there. |
| `remote_failed` | hc could not run it there: unknown machine, no answer in 30 s, or too much output. |
| `quota-off` | `quota`: the person turned Usage off (config.json `quota`). Nothing was read. |
| `pr-status-off` | `pr-status`: the person turned PR status off (config.json `pr_status`). Nothing ran. |
| `bad-url` | `pr-status`: not `https://github.com/<owner>/<repo>/pull/<n>`. Nothing ran. |
| `no-gh` | `pr-status`: GitHub's command line tool (`gh`) is not installed on that machine. |
| `gh-failed` | `pr-status`: `gh` failed (not signed in, no such pull request, no answer in 20 s); `message` has its first line. |
| `history-off` | `history`, `history-show`: the person turned History off (config.json `history`). Nothing was read. |
| `checksum` | `helper install`: the file is not the one the user said yes to, or it arrived changed. Nothing was installed. |

### `version`

```json
{"commands":["version","feed","status","card","approve","answer","send","paste-image","helper","update-check","queue","phone","commands","glance","summary","summary-models","summary-usage","resources","open-check","search","picture","quota","history","history-show","pr-status","statusline","interrupt"],"release":"0.9.0","type":"version"}
```

`commands`: the commands this sidecar has. The mod hides actions whose command is missing.
`release`: the Flockbook release this helper was built for (`x.y.z`, what `update-check` compares with), or
`null` for a build from source. The release's package job checks that every helper it ships says the tag's version.

### `update` (`update-check`)

```json
{"command":"curl -fsSL https://github.com/minchenlee/flockbook/releases/latest/download/install.sh | sh","current":"0.8.0","latest":"0.9.0","state":"newer","type":"update"}
```

`command`: the one-line install for the helper's system (`install.ps1` on Windows).
`state`: `newer` (show the line), `current`, `dismissed` (`--dismiss` hid that version), `off` (config.json
`check_updates: false`; nothing asked), `unknown` (the sidecar has no release version: built from source; nothing
asked), `no-home`, or `error` (no answer yet, for example offline). Only `newer` shows anything. It asks
`api.github.com` for the latest release at most once a day, and keeps the answer in `<home>/flockbook/update-check.json`.

### `phone` (`phone status`, `on`, `off`)

```json
{"port":8787,"qr":"<home>/flockbook/phone-qr-1a2b3c4d.svg","read_only":false,"serve":{"command":"tailscale serve --bg 8787","reason":null,"set":true,"url":"https://box.tail1.ts.net/"},"service":{"file":"/home/me/.config/systemd/user/flockbook-serve.service","kind":"systemd","message":null,"state":"running"},"tailscale":{"dns":"box.tail1.ts.net","login":"me@example.com"},"tailscale_error":null,"type":"phone","user":"me@example.com"}
```

The phone page (`serve`, SERVE.md) as a user service. Every answer has this line, also after an `error`.
`on` writes the service file that `serve --print` makes, with a marker line and the app's `HC_SESSION` /
`HC_SOCKET`, and loads it (launchd agent `~/Library/LaunchAgents/dev.flockbook.serve.plist`; systemd user unit
`~/.config/systemd/user/flockbook-serve.service`). Run again, it writes the file again with the current
settings and restarts it. `off` stops it and removes that file, only when it has the marker.

- `tailscale`: the login and machine name from `tailscale status --json`, or null with `tailscale_error`.
- `user`, `port`, `read_only`: config.json `phone_user` (empty: the Tailscale login), `phone_port` (8787),
  `phone_read_only` (false).
- `serve`: whether Tailscale Serve sends to that port (`tailscale serve status --json`; only read), its
  address, and the one command to set it. When 443 `/` already goes to another local service, the plain
  command would replace it: `command` is `tailscale serve --bg --https=8443 <port>` (the first free of 8443,
  10443, …) and `reason` says why (else null). The address keeps a port other than 443
  (`https://box.tail1.ts.net:8443/`). `qr`: an SVG QR code of the address, once it is set:
  `<home>/flockbook/phone-qr-<8 hex of its sha256>.svg`, a new name for a new address; the helper removes its older
  `phone-qr*.svg` files there. The mod draws it from the path under the app home (`svg()` reads from the app root).
- `service.state`: `off` (no file), `running`, `stopped`, `error` (`message` says where its log is), or
  `by-hand` (a file without the marker; never changed).

### `installed` (`helper install`), `removed` (`helper remove`)

```json
{"bytes":4371392,"machine":"box","parts":1,"path":"~/.local/share/flockbook/helper/0.1.0/flockbook-modfeed","sha256":"7ac5…","source":"release","type":"installed"}
{"machine":"box","path":"~/.local/share/flockbook/helper","type":"removed"}
```

### `files`, `image` (`paste-image --dir <folder>`)

```json
{"paths":["/home/you/Desktop/Shot 1.png","/home/you/notes.txt"],"type":"files"}
{"path":"/home/you/.config/herdr-app/flockbook/paste/paste-20261105-140000-A1B2C3.png","type":"image"}
```

What ⌘V in the reply box attaches. `files`: files copied in Finder or a file manager (file URLs), in order;
an `image` line with `path: null` follows it. Otherwise `image`: `path: null` when the clipboard holds plain text
(also beside an image, as Excel, Numbers and Word put it) or nothing, so the box types the text; else the
clipboard's image saved as a new PNG in the folder (PNG as it is; on macOS TIFF and other image types are turned
into PNG). Pastes older than a day in that folder are removed; other files never.

### `log` (`feed`)

```json
{"agent":"claude","cursor":"3.9c1d….0.48213.5be0…","model":"claude-opus-5-5","path":"/…/session.jsonl","size":48213,"start":0,"type":"log"}
```

| Field | Meaning |
|---|---|
| `agent` | The agent kind: `claude`, `codex`, `pi`, `omp`, `cursor`, `grok`, … |
| `path` | The session log, or `null` when none was found yet (then `splice` has `count` 0). |
| `start`, `size` | The byte range read: from `start` (a line start) to `size`. |
| `cursor` | Opaque. Pass it back as `--cursor` on the next `feed` for this terminal. |
| `model` | The model the log names last, when known. |

### `unchanged` (`feed`)

```json
{"type":"unchanged"}
```

The log did not change since `--cursor`. The mod keeps its rows. No `splice` follows.

### `splice` (`feed`)

```json
{"at":12,"count":15,"type":"splice"}
```

The mod drops its rows from index `at` on, then appends the `row` lines that follow (`count - at`
of them). `count` is the number of rows after the splice. Without a valid `--cursor`, `at` is 0
and every row follows.

The sidecar reads the same range again each time and compares. A tool result that arrives later,
a footer that moves to the turn's new last row, or an approval that resolves, all show as a splice
from the first changed row. When the range grows past 8 MB, the sidecar starts a new 2 MB tail
(`at` 0, a new `start`).

### `older` (`feed --before <start> --path <log>`)

```json
{"count":83,"path":"…","start":74885870,"type":"older"}
```

The rows of the 2 MB of the log that end at `start` (the tail's start, or the last `older` start),
whole lines only. The `row` lines follow. `start` 0: the log's first row is in it. The cache and
the cursor are not touched. A `moved` error: the agent now writes another log than `--path`.

### `newer` (`feed --after <start> [--until <offset>] --path <log>`)

```json
{"count":61,"end":2097410,"more":true,"path":"…","start":1048211,"type":"newer"}
```

The rows of the 2 MB of the log from `start` (a line start, such as a `hit`'s `line` or the last `newer` `end`) on,
whole lines only, and not past `until` (the tail's start, so the two meet). A line still being written (no
newline at the end of the log) is left out. The `row` lines follow. `end`: where the next `--after` goes on.
`more`: lines are left before `until` (or the log's end). A range with no rows reads on, up to 8 MB. The cache and
the cursor are not touched. A `moved` error: the agent now writes another log than `--path`.

A page (`older` or `newer`) may end anywhere in a turn. The helper reads on past its end (2 MB at most) for what the
log says about the page: its calls and questions have the results that came later, and a turn that goes on after the
page has no `footer` in it. The rows after the page are not in the answer. A run of tool calls that goes on over the
end is two `tools` rows, one in each page.

The chat's jump window: `feed --before <hit upto>` (the hit's message is the last row but the turn footer), then
`feed --after` from the page's last `end` to show newer rows, until `more` is `false` and the window joins the tail.

### `hit` (`search`)

```json
{"at":[[4,9],[31,36]],"k":"user","line":1048211,"row":"7f3c-0","ts":1764478872000,"type":"hit","upto":1049630}
```

One per message whose text has `--q`: a `user` row (also a note from another agent) or an `assistant` row. Tool
calls, results and status rows are not searched. Matching folds case for each character (Unicode lowercase; CJK
and other scripts match as typed); there is no case toggle. The text searched is the row's `text` as `feed` sends
it (cut at 20000 characters, a note without its `<hc>` tag).

| Field | Meaning |
|---|---|
| `row` | The row's `id`, as `feed` gives it. |
| `k` | `user` or `assistant`. |
| `at` | The matches in `text`, as UTF-16 `[start, end)` (JavaScript string offsets); they do not overlap. |
| `line` | The file offset of the log line that made the row. |
| `upto` | The offset of the next line: `feed --before <upto>` gives a page that ends with this message. |

The hits come newest first. Without `--before` the search reads the last 64 MB (`--bytes`) of the log; Claude and
Codex logs are read in parts this way, other agents' logs whole. `end.before` > 0 with `more` true: run
`search --before <end.before> --path <end.path>` for the older part. `end.size`: the log's size when it was read
(the mod shows progress as `1 - before/size`). After `--limit` hits (500 by default) the search stops:
`capped` true, `more` false. No log: `path` null, `hits` 0.

### `row` (`feed`)

With `--pictures` (what `serve` asks for, also with `--before`), the log is parsed with each line's offset, and
`user` and `tools` rows with pictures get `pics`: one entry per picture, the owner's for a user row, the calls'
result pictures in call order for a tools row. `{"format":"png","width":3,"height":4,"offset":1290,"index":0,
"digest":"<16 hex digits>"}`: the line's file offset, the picture's place in that line, and the first 8 bytes of
the SHA-256 of its base64. A picture the agent keeps as a file (agy's step media) has `file` (its path) and no
`offset`; its `digest` is of the path. The mod passes `--pictures` for terminals on this machine, to show the
pictures (`picture`); a terminal on another machine shows the count only.

One per conversation row, in order. `id` names the same message whatever range was read: the tail, a page
with `--before`, or Resources (which reads from the file's start). Claude ids come from the log; Codex, Grok and
Cursor ids from the message's line offset (`cx@1290`). The mod keys row heights by it.

| `k` | Fields | Shown as |
|---|---|---|
| `user` | `text`, `ts`, `images` (count, when any) | A right-aligned bubble. |
| | `pics` (with `--pictures` only) | The pictures as thumbnails under the text (mod: `picture`); also for `serve`. |
| | `from` (a note from another agent) | One line, "↳ docs-worker: first line", that opens to the whole note. |
| `assistant` | `text` (markdown), `ts`, `links` (when it has any) | Full-width markdown; the links can be clicked. |
| `tools` | `chips`, `ts` | A chip: "Ran 3 commands", expands to the calls. |
| `perm` | `perm`, `text` (the title), `ts` | The approval card (when `perm.state` is `pending`). |
| `question` | `question`, `ts` | The question card. |
| `status` | `text` | A centered note ("Context compacted"). |
| `sep` | `text` ("14:05", "Yesterday 09:12", "Mon 2 Nov 18:30") | A time separator. |
| `footer` | `text` ("01:41 · Worked 36s · 3 tools") | The turn footer, under the turn's last row. |

A note from another agent is a message that is one `<hc from="t2 docs-worker">…</hc>`, as herdr-core's `hc send`
types it. Its `user` row has `from` (the sender as hc wrote it: the terminal, then the name when it has one; `""`
without one) and `text` without the tag. A mod that does not know `from` shows the text as a bubble.

A `shell` row contains a command the user entered with Claude Code's `!` shortcut.
Its `text` is the literal command without the shortcut prefix. Render it as selectable
code. The row carries no execution request, exit status, stdout or stderr.

```json
{"id":"u1","k":"user","text":"Fix the login bug","ts":1793670000000,"type":"row"}
{"id":"cmd-0","k":"shell","text":"git status","ts":1793670000500,"type":"row"}
{"from":"t2 docs-worker","id":"u2","k":"user","text":"Done: notes updated.","ts":1793670001000,"type":"row"}
{"id":"a1","k":"assistant","text":"Looking at it now.","ts":1793670005000,"type":"row"}
{"chips":[{"calls":[{"done":true,"error":false,"name":"Bash","output":"ok","summary":"swift test"}],"symbol":"terminal","text":"Ran a command"}],"id":"a1-t3","k":"tools","ts":1793670006000,"type":"row"}
{"id":"f-a2","k":"footer","text":"01:40 · Worked 36s · 1 tool","type":"row"}
```

`links[]` (assistant rows only, left out when there are none): what the agent points the human to in its reply, found by
the helper (`resources.rs`). Each: `start` and `end`, UTF-16 offsets into `text` (the text as sent, after the cut), and
`res`, the kind:

| `res` | What | Example |
|---|---|---|
| `doc` | An absolute path (`/…`, `~/…`) ending `.md .html .htm .pdf .png .svg`; also a link's or autolink's `file:` URL on this machine (`file:///…`, `file://localhost/…`: the path, percent-decoded, without `?…` `#…`) | `/home/me/plan.md`, `file:///home/me/My%20Plan.md` |
| `artifact` | A claude.ai artifact | `https://claude.ai/artifact/…`, also without `https://` |
| `pr` / `issue` / `ci` | A GitHub PR, issue or Actions run | `github.com/o/r/pull/12`, `/issues/7`, `/actions/runs/1870` |
| `local` | localhost, 127.0.0.1, a LAN address or `.local` host | `http://localhost:5173`, `localhost:3000` |
| `link` | Any other `http(s)` URL | `https://example.com/a` |

Found: bare URLs and paths, a Markdown link's address (once, not its label), an autolink `<…>`, and a code span that
holds only the target. The reply is read as CommonMark (pulldown-cmark, with tables);
only plain text is searched. Not found: user rows, tool output, code blocks, other text in code spans, pictures
(`![a](src)`), HTML (and the rest of a paragraph after an inline tag), reference links and definitions (`[a][1]`, `[1]: https://…`), a target that runs into an escape or
an entity (`\_`, `&amp;`), relative paths, paths with spaces. A target cut by the
`…` at the text cap is not a link. Punctuation at the end (`.` `,` `。`, a `)` without its `(`) is not part of a target.
`block` (left out when not set): the UTF-16 start of the chat block (the mod's `splitBlocks`: the text between code
fences and tables) where the mod writes the link as a Markdown link. The helper sets it only when both the whole reply
and that block read alone (as the mod draws it, with TextView) read the range as plain text: not code, a link's address,
an autolink, a picture (`!` before it) or HTML. So a link in a code box, a table, a code span, or on a line that drawn
alone is indented code has no `block`. The mod only writes: it writes the web kinds whose `block` is the block it draws
(TextView opens them); `doc` stays text for now. A link without `block` (an older helper, a row read before) stays
text. Both sides check the same cases: `Tests/Fixtures/resources/md-links.json` (`xplat/flockbook-modfeed/tests/md_links.rs`,
`herdr-app/test/links.test.mjs`).

A mod that does not know `links` ignores it. The helper that adds `block` gives `3.` cursors: an older `--cursor`
gets every row again in a `splice` at 0, so a chat read before gets its links with `block`.

```json
{"id":"a2","k":"assistant","links":[{"block":0,"end":33,"res":"pr","start":4}],"text":"PR: https://github.com/o/r/pull/9 ok","ts":1793670007000,"type":"row"}
```

`chips[]`: `symbol` (an SF Symbols name such as `terminal` or `doc.text`; the mod maps it to its own icon), `text` (the chip label), `calls[]`. Each call: `name` (the
tool), `summary` (command or path), `done` (a result arrived), `error`, `output` (the first 400
characters of the result, when done).

`perm`: `title`, `command`, `tool`, `toolUseId`, `state` (`pending` or `resolved`). A pending
`perm` row means the log ends with a call that has no result yet. Whether the agent waits for an
approval is the `card` command's job.

`question`: `toolUseId`, `agent`, `delivery` (`picker`: keys drive the agent's picker;
`message`: the answer is a normal message), `state` (`pending`, `answered`, `declined`),
`answers` (when answered), `questions[]` with `id`, `header`, `text`, `multi`, and `options[]`
(`label`, `detail`, `recommended`).

### `status` (`status`)

```json
{"agent":"claude","source":"statusline","tags":[{"kind":"model","text":"Opus 5.5","warn":false},{"kind":"effort","text":"high","warn":false},{"kind":"context","percent":37,"text":"ctx 37%","warn":false},{"kind":"cost","text":"$0.42 est.","warn":false}],"type":"status"}
```

| Field | Meaning |
|---|---|
| `source` | `statusline` (Flockbook's status line wrapper is on), `log` (only the model, from the log), `none`. |
| `tags[]` | `kind` (`model`, `effort`, `context`, `cost`, `own`), `text`, `percent` (context only), `warn` (context 80% or more). |

The mod adds the cwd, the branch and the agent name from herdr-app's own `panes()` data.

### `quota` (`quota`)

What is left of each agent account's limits, as the provider itself reports it. The helper reads files on this
machine only: nothing goes to an agent or over the network, and nothing is estimated from tokens. One line for
each agent program found here (Claude Code: its config folder exists; Codex: `~/.codex/sessions` exists).

```json
{"age":4,"agent":"claude","at":1797000000,"source":"statusline","tightest":300,"type":"quota","windows":[{"label":"5h","left":15,"level":20,"minutes":300,"resets_at":1797007200,"resets_in":"2h","used":85},{"label":"7d","left":81,"level":null,"minutes":10080,"resets_at":1797350000,"resets_in":"4d 2h","used":19}]}
{"agent":"codex","source":"none","type":"quota","why":"no-reading","windows":[]}
```

| Field | Meaning |
|---|---|
| `agent` | `claude` or `codex`. |
| `source` | `statusline`: the newest record Flockbook's status line wrapper saved (Claude Code's `rate_limits`; any session of the account, at most 24 h old). `rollout`: the newest `token_count` event with `rate_limits` in Codex's own logs (at most 7 days old). `none`: no reading. |
| `why` | With `none`: `statusline-off` (Claude Code's settings do not run Flockbook's status line wrapper, so nothing saves its numbers) or `no-reading` (nothing reported yet: no subscription, or no answer from the provider yet). |
| `at`, `age` | When the reading was taken (Unix seconds), and how many seconds ago. The mod marks a `statusline` reading older than 10 minutes as old, a `rollout` one older than an hour (Codex writes its numbers only while it runs). An old reading still sends the low-usage notice while its window has not started again (the use can only have grown since). |
| `windows[]` | `minutes` (300: five hours; 10080: a week), `label` (`5h`, `7d`), `used` and `left` (percent, whole numbers, 0 to 100), `level` (20, 10 or 5 when that little or less is left, else `null`), `resets_at` (Unix seconds or `null`), `resets_in` (`2h 14m`, `4d 3h`, `12m`, `now`, or `null`). A window whose reset time has passed has started again: `used` 0, `left` 100, `resets_at` and `resets_in` `null` until the provider reports the new window (the Mac app's rule too). |
| `tightest` | `minutes` of the window with the least left. |
| `models[]` | Codex only, when its logs have them: the limits that are one model's own (a `limit_id` other than `codex`), newest reading of each: `id`, `name` (the provider's `limit_name`, or `null`), `at`, `age`, `windows[]` as above. |

Error: `quota-off`.

### `history` (`session`) and `history-show` (`shown`, `turn`)

The conversations Claude Code and Codex kept on this machine, from their own logs (Claude Code:
`<config folder>/projects/*/*.jsonl`, without the side conversations of sub-agents; Codex:
`~/.codex/sessions/<year>/<month>/<day>/rollout-*.jsonl`). Nothing is changed, nothing goes to an agent or over
the network. `--folder` keeps the conversations that ran in exactly that folder; `--limit` is 200 when left out.
`--query`: only the conversations with every word (case ignored) in their title, folder, id, agent name, or in the
messages the person wrote and the agent answered (not tool output, not an agent wrapper's own blocks; the last 32 MB
of each log). Every log is looked at, not only the newest, and each line then has `match`: the line of the
messages where the first word only they had is (at most 140 characters, `…` where it was cut), or `null` when the
title, folder, id or agent name had all the words. Titles and `match` are plain words: HTML's character references
read (`&lt;` is `<`) and Markdown's marks taken out (`**`, backticks, a list's `-`, a heading's `#`, a link's address).
`--agent` keeps one agent's conversations. `--from <i> --scan <n>`: only the `n` logs from index `i` on (newest
first), so a long search can show what it found while it goes on; a last line `{"type":"scanned","next":j,"total":N}`
says where the next part starts (`next` = `total` when every log was looked at). Without a query (and without
`--scan`) a last line `{"type":"listed","more":true,"total":N}` says whether older conversations were left out and
how many logs there are.

```json
{"agent":"claude","at":1797000000000,"cwd":"/w/app","fork":["claude","--resume","1111-aaaa","--fork-session"],"id":"1111-aaaa","path":"/home/me/.claude/projects/-w-app/1111-aaaa.jsonl","resume":["claude","--resume","1111-aaaa"],"title":"Fix the login flow","type":"session"}
```

| Field | Meaning |
|---|---|
| `agent` | `claude` or `codex`. |
| `id` | The agent's own id of the conversation. |
| `cwd` | The folder it ran in, or `null`. |
| `title` | The start of the person's first message (one line), or `null`. |
| `at` | When the log last changed (Unix milliseconds). |
| `path` | The log; `history-show` takes it. |
| `auto` | Run with no one at it: Claude Code's `entrypoint` starts with `sdk` (`claude -p`, the Agent SDK), Codex's `originator` has `exec` or its `source` is `exec`. The History screen folds these together. |
| `branch` | The git branch it ran on (Claude Code's `gitBranch`, Codex's `git.branch`), or `null`. |
| `resume`, `fork` | The agent's own command (argv) that goes on with the conversation, and the one that starts a new conversation from it; `null` when the agent has none (Codex: no `fork`). The mod runs it in a new tab in `cwd`. |

`history-show` answers for a `.jsonl` file inside those two folders only (after links are followed); anything else
is the error `read`. `shown` has `agent`, `earlier` and `later` (true when messages were left out before or after the
ones given) and `hits`; then `info`; then up to 60 messages, oldest first: `turn` with `role` (`user` or
`assistant`), `text` (at most 4000 characters), `at` (Unix milliseconds or `null`) and `tools` (how many tools that
answer used, when any). Without `--query` they are the last 60. With it they start 4 messages before the first one
that has one of the words (read where it is in the log when the end has none), each turn has `hit` (true when it has
one of the words), and `hits` counts them.

`info`: `started` (the log's first timestamp, Unix milliseconds, or `null`), `branch`, `first` (the start of the
person's first message, as a title), and for a log up to 32 MB `messages`, `edited` (files changed: Claude Code's
Edit, Write, MultiEdit and NotebookEdit; Codex's patches) and `commands` (Claude Code's Bash; Codex's shell calls);
`null` for a longer log.

The helper keeps an index beside the settings (`<app home>/flockbook/history.idx`, for the owner only): each log's
list line, where its messages are, its counts, and a set of bits that says which three-byte pieces its messages have.
It has no message text. A list or a search then opens only the logs that changed or can match, and the answer is the
one it would give without the index (a log whose size or change time is another is read again). A `history` that finds
the index behind starts `history --index` (its own process, one at a time, at most every 10 s) and does not wait for
it. With an index, `--scan <n>` counts only the logs that are not in it. History turned off removes the index.

Errors: `history-off`, `read`.

### `statusline` (`statusline state|on|off`)

Flockbook's status line wrapper in Claude Code's settings, for the `quota` line of Claude Code when the Mac app is not
there to put it in (the usage card's Turn on). Claude Code tells what is left of its limits only to its status line
command. `on` writes the wrapper `~/.config/flockbook/statusline/flockbook-statusline` (POSIX sh, mode 700; the same
script the Mac app writes on a host), keeps the person's own `statusLine` in `~/.config/flockbook/statusline/lines`
(`.original`, and its command in `.original-command`) and puts the wrapper in its place: Claude Code runs the
wrapper, which runs their command with the same input and prints its output unchanged, and saves the input there for
`quota`. The settings file is backed up next to it first (`settings.json.flockbook-statusline-<time>.bak`; the first
and the newest four are kept), read again right before the write (left alone when it changed meanwhile), written
whole with its mode; a link is refused. `off` puts their line back (or none, when they had none). `state` only reads.

```json
{"backup":"/home/me/.claude/settings.json.flockbook-statusline-20261219-101500.bak","dir":"/home/me/.config/flockbook/statusline/lines","settings":"/home/me/.claude/settings.json","state":"on","type":"statusline","wrapper":"/home/me/.config/flockbook/statusline/flockbook-statusline"}
```

`state`: `on`, `off`, `moved` (an older copy of this wrapper with the same folder; `on` fixes the path), `replaced`
(it was on, and the person set another line since) or `elsewhere` (another Flockbook's wrapper is in: the Mac app's,
which `quota` reads already; `on` is refused then). `backup`: `null` when nothing was written or there was no file.

Errors: `statusline` (the message says why), `usage`.

### `pr-status` (`pr`)

What GitHub says about one pull request, for its row in the Resources window. The helper runs the person's own
`gh` (`gh api graphql`, one read) with the login `gh` already has: it stores no token and writes nothing. Only an
address of the form `https://github.com/<owner>/<repo>/pull/<n>` is taken (what follows the number is ignored); the
owner, the repository and the number go to `gh` as variables. With `--terminal` of an agent on another machine, the
helper there answers (that machine's `gh`).

```json
{"branch":"fix-login","checks":{"failed":1,"failing":[{"name":"tests","url":"https://github.com/acme/app/actions/runs/1/job/2"}],"passed":4,"pending":0,"skipped":1,"state":"failure"},"draft":false,"mergeable":"mergeable","number":12,"repo":"acme/app","review":"changes_requested","reviews":[{"author":"ann","state":"changes_requested"}],"state":"open","threads":{"items":[{"author":"ann","line":40,"outdated":false,"path":"src/login.rs","text":"This can be empty."}],"unresolved":1},"title":"Fix the login flow","type":"pr","url":"https://github.com/acme/app/pull/12"}
```

| Field | Meaning |
|---|---|
| `state`, `draft` | `open`, `closed` or `merged`; a draft. |
| `review`, `reviews[]` | GitHub's review decision: `approved`, `changes_requested`, `review_required` or `none`; and each reviewer's latest approval or request for changes (`author`, `state`). |
| `mergeable` | `mergeable`, `conflicting` or `unknown` (GitHub has not worked it out yet). |
| `checks` | The checks of the last commit: `state` (`failure` when any failed, else `pending` when any runs, else `success`, `none` without checks), the counts `passed`, `failed`, `pending`, `skipped`, and `failing[]` (at most 10: `name`, `url`). |
| `threads` | The review comments not resolved: `unresolved` (of the first 100 threads) and `items[]` (at most 10: `path`, `line`, `outdated`, `author`, `text`: the first line of the first comment, at most 200 characters). |

Errors: `pr-status-off`, `bad-url`, `no-gh`, `gh-failed`, `usage`, and for another machine `remote-off`, `no-core`, `remote_failed`.

### `glance` (`glance`)

What each agent's last turn did, read from its log by rules. No model runs and nothing leaves the machine. One line
for every agent terminal on this machine, in herdr-core's order; a terminal on another machine gets none.

```json
{"agent":"claude","commands":3,"edited":5,"ended":1793670036000,"id":"a5-0","path":"/…/session.jsonl","said":"I found two ways.","terminal":"t7","tests":"passed","test":"pytest","type":"glance"}
```

The mod reads it for the chat's "Since you left" card: `id` to see whether the agent wrote more while the chat was
not on screen, and the counts for the card's line from the log ("Edited 5 files · pytest passed after the last
edit"). With the setting Summaries on, `said` and `ended` choose which agents' turns go to `summary`.

The last turn is everything after the newest user message in the last 2 MB of the log.

| Field | Meaning |
|---|---|
| `terminal`, `agent`, `path` | The terminal address, the agent kind, its log (`null`: none found; the counts are then 0). |
| `id` | The id of the turn's newest item. Another id means the agent wrote more. Absent: an empty log. |
| `ended` | When the turn's newest item came (ms since 1970). |
| `edited` | Files the edit tools changed in the turn, each once. An edit made by a shell command is not seen. |
| `commands` | Shell commands with a result. |
| `failed` | The newest finished command's first line, when it failed. Absent: it passed, or no command. Codex's log has no error flag: its exit code is read from the start of the output. |
| `tests` | The newest test command that finished after the last edit: `passed`, `failed`, or `ran` (its output went into a pipe without `pipefail`, so the exit code is not the tests'). `none`: a code file was edited and no test command finished after the last edit. Absent: no test command, and no edit but to files of words (`.md`, `.txt`, `.rst`, `.adoc`, `.org`, `.csv`, `.tsv`, `.log`). |
| `test` | That command's short name (`pytest`, `cargo test`). A test command is known by its program's name only: `pytest`, `tox`, `nox`, `unittest`, `jest`, `vitest`, `mocha`, `ava`, `rspec`, `phpunit`, `ctest`, `npm`/`yarn`/`pnpm`/`bun` `test`, `go test`, `cargo test`, `cargo nextest`, `swift test`, `deno test`, `dotnet test`, `node --test`, `playwright test`, `mvn test`, `gradle test`, `make`/`just` `test`, `xcodebuild test`; also after `sudo`, `env`, `npx`, `uv run`, `python -m`, `timeout <n>`, and after the `--` of a wrapper. |
| `said` | The first sentence of the turn's newest message, without markdown marks (at most 160 characters). In `said` a path that starts with `/` or `~/` is its last name only (`/w/src/a.rs` reads `a.rs`). |

`--cache`: where each agent's log is (as for `feed`). The lines are kept beside it in `glance.json` and reused
while a log's size and change time are the same, so a call is cheap when nothing was written. A line kept by a
helper that wrote other fields is not reused.

### `summary` (`summary`)

Two lines about an agent's last turn (the state of the work, and what it needs from the owner), written by a small model, for the chat's "Since you left" card. Off unless config.json has `"summaries": "on"`
(the mod's Flockbook settings, Summaries); while off the answer is the error `summaries-off`, nothing is read and
no program runs. The mod asks only for an agent that stopped and wrote something, once per turn, at most 3 at a
time (one call each, side by side), the newest first. It asks for every such agent on this machine, not only the one
whose chat is open, but only while a chat screen is open (the mod polls from the chat screen). Back from the Overview,
the card can show before its summary; the summary lines come in when the model answers.

```json
{"by":"claude","cached":false,"id":"a5-0","model":"claude-haiku-5-5","needs":"Say whether to update the changelog.","state":"The parser skips empty lines and the tests pass.","terminal":"t7","type":"summary"}
```

| Field | Meaning |
|---|---|
| `id` | The turn's newest item, as in `glance`. A summary is for that turn only. |
| `state` | One sentence: the state of the work (at most 240 characters). |
| `needs` | What the owner must do or decide now, or `null`. |
| `by` | The program that wrote it: `claude`, `codex` or `pi`. |
| `model` | The model that wrote it; for Codex and pi with none named, "Codex's default model" or "pi's default model". |
| `cached` | The kept answer for this turn (`summary.json` beside `--cache`); the model did not run. When a new answer is kept, the answers of terminals that are no agent on this machine any more are dropped. |

How it runs: one program, once, without a terminal (hc `machine.exec` `argv`, no shell, 60 s), in an empty folder
(`flockbook-summary` in the temp folder). Which program: config.json `"summary_by"` (Flockbook settings, Summary
written by): `own` (the default: the program of the agent that wrote the turn; Claude Code, Codex and pi agents), or
`claude`, `codex` or `pi` for the turns of every agent. `"summary_model"` (Summary model) names the model for a chosen
program: letters, digits and `._:/-`, at most 80, not led by `-`; anything else is not used. With `own` it is not used.

| Program | Arguments | Model when none is named |
|---|---|---|
| Claude Code | `claude -p --model <model> --no-session-persistence --tools "" --disable-slash-commands --strict-mcp-config --setting-sources "" --system-prompt <fixed text>` | `claude-haiku-5-5` |
| Codex | `codex exec --sandbox read-only --ephemeral --skip-git-repo-check --ignore-rules --ignore-user-config --color never -c model_reasoning_effort="low" --disable hooks --disable apps [-m <model>] -` | the one Codex uses by default |
| pi | `pi -p --no-session --no-tools --no-extensions --no-mcp --no-skills --no-prompt-templates --no-context-files --no-approve --no-themes --system-prompt <fixed text> [--model <model>]` | the one pi uses by default |

Claude Code and pi run with no tools, no saved session, no settings or context files, no MCP servers. (`claude
--bare` is not used: it reads no login, so an account without an API key would fail. Hooks of installed plugins may
still start.) Codex cannot run without its tools: it runs in a sandbox that only reads, with no rules, no config
file, no hooks and no session file, and it has no system prompt option, so the fixed text leads its stdin.
The stdin: the owner's message that started the last turn (at most 1 500 characters), the end of what the agent wrote in that
turn (at most 6 000), and one line of the `glance` facts. With `own` the text goes to the provider that agent's
conversation already goes to, on that agent's account, and nowhere else; with one program chosen it goes to that
program's provider, also for the turns of other agents.
The answer must have a line `STATE: …`; `NEEDS: …` is optional and `NEEDS: nothing` means none. Other
lines are dropped. A kept answer is for one turn, one program and one model: after a change of either the turn is
asked again, and so is an answer kept by a helper that asked for other lines.

Each run of a model adds one line to `summary-usage.jsonl` beside `--cache`: the time, the program, the model, the
characters that went (the stdin, and the fixed text when it goes apart) and came, the time it took, and whether it
worked. Claude Code runs with `--output-format json`: its answer is the JSON's `result` (`is_error` true is a failed
run), and the line also holds `tokens_in` (input, cache read and cache write tokens), `tokens_out` and `cost_usd`
(the cost Claude Code counts at API prices). No word of the turn or of the answer is in it. A kept answer is not a run.

`summary-usage --cache <file> [--since <ms>]…`: one line for each `--since` (0 with none), from that count:

```json
{"cost_usd":0.42,"failed":1,"got":5149,"ms":412000,"runs":42,"sent":96321,"since":1793635200000,"tokens_in":61000,"tokens_out":2100,"type":"summary-usage"}
```

`runs`: the runs of a model from `since` on; `failed`: those that gave no summary; `sent`, `got`: characters (the
programs do not all say their tokens); `ms`: the time they took together; `tokens_in`, `tokens_out`, `cost_usd`: of the
Claude Code runs only (0 when none ran). The command only reads the
count. When the file is over 512 KB, lines older than 35 days are dropped (the file is written whole through a temp file).

Errors: `summaries-off`; `summary-unsupported` (with `own`, an agent whose program writes none; or a terminal on another machine);
`summary-none` (no conversation, or the agent wrote nothing in its last turn); `summary-failed` (the program is
missing, failed, ran out of time, or answered in another shape; `message` says which). A failure is not kept, so the
next call tries again.

### `models` (`summary-models`)

The models a program can run for a summary, for the list in the mod's settings. Nothing of an agent is read or sent.

```json
{"by":"pi","models":[{"id":"opencode-go/glm-5.3-flash","note":"1M context"}],"source":"program","type":"models"}
```

| `source` | Where the list is from |
|---|---|
| `built-in` | Claude Code: it has no command that lists models, so a short list is kept in the helper. |
| `file` | Codex: `models_cache.json` in its home (`CODEX_HOME`, else `~/.codex`), the models it shows in its picker. No program runs. |
| `program` | pi: `pi --offline --list-models`, run once without a terminal (hc `machine.exec`, 20 s). |

`id` is what `summary_model` takes. A name that is not in the list can still be set. Errors: `usage` (no such
program), `models-failed` (pi did not run).

The "Since you left" card shows the two lines under "Summary · written by a model, may be wrong", above the line
from the log, never in its place. After any error it shows the line from the log alone. No other screen shows them.

### `card` (`card`)

What the agent waits for now, or nothing. The mod polls it only for an agent that herdr-app shows
as blocked, and for a pending `question` row.

```json
{"command":"rm -rf build","kind":"approval","request":"toolu_01AB…","title":"Bash command","tool":"Bash","type":"card"}
{"kind":"question","question":{"agent":"claude","delivery":"picker","questions":[{"header":"Color","id":"Pick a color?","multi":false,"options":[{"detail":"warm","label":"Red","recommended":true},{"detail":"cool","label":"Blue","recommended":false}],"text":"Pick a color?"}],"state":"pending","toolUseId":"screen-…"},"request":"screen-…","type":"card","unread":0}
{"type":"card"}
```

| Field | Meaning |
|---|---|
| `kind` | `approval`, `question`, or missing (no card). |
| `request` | The id to pass to `approve` or `answer`. It stays the same while the same prompt is on screen. Approval: the prompt box on screen (its id covers the tool, the command and the options); the log's call id only when the log's call is that box. |
| `title`, `command`, `tool` | Approval: what it asks to run, from the box on screen (or the log's call when it is the box). |
| `answered` | Approval: `true` when this prompt was answered already (by any view) and is still drawn. The mod shows no buttons. |
| `question` | Question: the same object as in a `question` row. |
| `unread` | Question: how many more questions exist than the card shows (Claude shows one at a time). `answer` reads them itself. |
| `blocked` | Question: why `answer` would refuse before any key, because the terminal's review screen could not show the answers (a hooked Claude question set: an option with a comma or a `●`/`→` mark, two options alike, or such an own answer). `card --answers` (the `answer` format, the answers so far) also checks the own answers. Missing while `unread` > 0. The mod turns Send off and shows it with a button that opens the terminal. |

An approval card appears only when the screen shows the prompt ("Do you want …?" with "1. Yes").
A running tool is not an approval.

### `queued` (`queue`)

The agent's own queue: messages typed while it works that it has not taken yet. Read only; the screen is read only
while a Claude Code, Codex or Grok Build agent works. No queue: `agent` is `""` and `items` is empty.

```json
{"type":"queued","agent":"claude","items":["Also check the lint step.",null],"pullable":true,"pullsAll":true}
```

- `items`: oldest first; `null` is a queued message whose text neither the log nor the screen shows.
- `pullable`: the agent's input box is empty, so the queue can be pulled back now.
- `pullsAll`: Claude Code (Up takes back every queued message as one text).

### `res` (`resources`)

What the agent pointed the human to in this conversation: one line per resource, newest first (by the last mention; in
one reply, the later target first). Read only.

```json
{"type":"res","id":"9c1e…","kind":"doc","target":"/home/user/notes/plan.md","title":"The plan","detail":"~/notes","row":"a3-0","first_ts":1793670005000,"last_ts":1793670020000,"mentions":2,"exists":true}
```

- Collected with the same rules as a row's `links` (assistant text only), and the claude.ai artifact URL in the result of
  a successful Artifact publish (its `title` from the call's input). Not collected: what the person typed, other
  tools' input and output, relative paths.
- Commands (`cmd`, assistant text only): a fenced code block whose language (the info's first word, any case) is
  none, `sh`, `bash`, `zsh`, `shell` or `console`, holding one command: one line, or lines joined by a `\` at
  their end; a leading `$ ` is dropped; at most 400 characters. Not commands: a block with more lines (a script, a
  command and its output), other languages (`text`, `log`, `json`…), indented code, inline code, a comment.
  `target`: the command as written (its lines kept), trimmed.
- `kind`: `doc`, `artifact`, `pr`, `issue`, `ci`, `local`, `link`, `cmd`. A mod ignores kinds it does not know.
- `id`: FNV-1a (hex) of the normalized target; the same target is one item. A doc: its absolute path (`~/` is the
  home of the machine the agent runs on).
- Docs also come from relative paths in a reply (`docs/a.md`, `./a.md`, in text, a code span or a link; not a bare
  file name, an address without its scheme, a pattern or a placeholder). Where it opens: the one file under the
  folders the log names (`cwd`) or the pane's folder; else the one under a folder a command went to (`cd /…`) or the
  one doc path a tool call named (`file_path`, `path`, `notebook_path`; agy's `Path`, `AbsolutePath`, `TargetFile`) that ends in it. None, or more than one: not listed (once its file is there, a
  later read lists it). Found, it is the item of that file: one `id` with the absolute mentions of it. Feed `row`
  `links` do not carry relative paths. `local`: one per host:port, `target` the newest URL. PR, issue, CI run: their
  GitHub page (`/pull/12/files` is `/pull/12`). Other URLs: host lowercase, without `#…` and a trailing `/`. A
  command: the command trimmed (key `cmd:<command>`).
- `title`: a doc's first `# ` heading (Markdown) or `<title>` (HTML) in its first 4 KB, else its file name; an
  artifact's title (from the publish call, else its page's `<title>` when that file is here); `o/r#12`, `CI run 1870`, `localhost:5173`, host and path; a command's: the last line of the paragraph or heading right
  before its block (an ending `:` or `：` dropped, at most 80 characters), else the command's start (60). `detail`: a
  doc's folder (`~` for the home), a URL's host, or `o/r`; a command on one line (each line's ending `\` dropped).
- `row`: the `id` of the feed `row` with the last mention. `first_ts`, `last_ts`: ms, or null.
- `exists`: docs only; the path's real file (links followed) is a file now, and the real file's extension is a doc kind
  (`md`, `html`, `htm`, `pdf`, `png`, `svg`). A `preview.md` link to `notes.txt` or to a folder: `false`. It can be old
  by the time the person clicks: the mod asks `open-check` before it opens a file.
- The whole log is counted, at any length. `row` can be older than the rows the chat has loaded: then "Show in chat"
  does nothing.
- With `--cache`, the helper keeps what it parsed in `resources/<hash of the terminal>.json` beside it (one file per
  terminal, written through a temp file and renamed; at most 64 files, the newest kept, and files not changed for 7
  days are dropped; a file that does not parse counts as none). Next time it parses only the lines after a safe start and gives
  the same answer as a whole read; a log that is shorter, changed at its start or another file is read whole. Without
  `--cache` the whole log is read each time.
- `end` has `cursor` (null when the agent has no log) and `full`. Pass the cursor back as `--since`: the same log,
  unchanged, gives no `res`; the same log, grown, gives only the resources mentioned after the cursor's newest one
  (`full` false: merge them by `id`). Another log, a shorter one or a bad cursor gives them all (`full` true: replace).
  The cursor (`r4.…`) holds a mark of the log file (device, inode, birth time) and of its bytes: another file at the same path
  (a log written again, of the same size or bigger) is another log. A kept state of other rules also gives them all, and so does a relative doc path that now
  opens another file (or opens one now): its item has another `id`. An older cursor (`r1.`, `r2.`, `r3.`) gives them all once. A result that comes for a tool call
  before the kept start also gives them all.
- `--chunk <bytes>` (optional; the mod sends 8 MiB): a log that would be read whole from its start (no kept state that
  fits it) and is longer than that is read in parts, newest first: about that many bytes from the end, then the bytes
  before it, each part twice as long as the one before, up to 8 times the first. A part starts at a line whose first
  item is text and after which no result comes for a call before it, so no run of tool calls is cut; with none near,
  the part grows. Each answer has all the resources found so far (`full` true: replace), and while older parts are
  left `end` also has `"more": true`, `read` (the bytes read so far, from the end) and `size` (the log's size when
  the load began). Its cursor (`p1.…`), passed back as `--since` with `--chunk`, reads the next part. The last part's
  answer has no `more`, the list a single read gives, and an `r4.…` cursor of the log as it was when the load began:
  lines written during the load come in the next delta. The load's state is a file of its own in `resources/` (another
  name than the kept state's, so an older helper never reads it), gone once the load is done. A `p1.…` cursor whose
  state is gone, or no longer fits the log, begins the load again; one without `--chunk` reads the log whole. Agents
  other than Claude Code and Codex are read whole (a Grok reply streams over several lines; pi and agy logs are
  trees), and so is a log whose load state cannot be kept (no `--cache`, or a folder that cannot be written). A helper before `--chunk` reads the log whole and
  answers without `more`: the mod takes that as done.

```json
{"type":"end","ok":true,"ms":4,"cursor":"r4.af63…ce1.48213.1793670020000.9c1e…07.5d2a…e4","full":false}
{"type":"end","ok":true,"ms":130,"cursor":"p1.af63…ce1.1115403525.1098626301.9c1e…07","full":true,"more":true,"read":16777224,"size":1115403525}
```

### `openable` (`open-check`)

The real file a doc path opens, looked at now: links followed (`canonicalize`), the real path must be a file, and the
real file's extension (lowercase) a doc kind (`md`, `html`, `htm`, `pdf`, `png`, `svg`). Read only; on this machine.

```json
{"type":"openable","ok":true,"path":"/home/user/notes/b.md"}
{"type":"openable","ok":false,"why":"Flockbook does not open this kind of file."}
```

- `path`: the real file. The mod opens this path, not the one it asked about.
- `why`: `File not found.`, `Not a file.`, `Flockbook does not open this kind of file.` or `The file name is not plain text.`
  (a real path that is not UTF-8, on Linux: it is not sent, so the mod never opens another path than the one checked), for
  the person to read.
- A helper without `open-check` (its `version` does not list it): the mod opens no file.

### `picture` (`picture`)

One row picture as a file the mod can draw or open. `--pic` is a `pics` entry as `feed --pictures` gave it, `--log`
the log that `feed` read. The picture is read back now: from the log line at `offset` (its fingerprint, format and
size must still match: a rewritten log shows nothing), or from `file`, which must sit in the log's own folder.
`--box`: a PNG thumbnail scaled to fit the box in pixels (never larger than the picture; a GIF's first frame).
`--view`: for the chat's picture viewer, fitted in 2048×2048 (never larger than the picture), named
`v-<digest>-<w>x<h>.png` (a JPEG, or a PNG over 6 MB, as `.jpg`); kept like a thumbnail.
`--full`: the picture as it is, for the default app; only one such copy is kept. Files go to `--dir` (the mod passes
`<herdr-app home>/flockbook/pictures`; made mode 700, files 600), named `<digest>-<w>x<h>.png` or
`full-<digest>.<ext>`, written whole (temp file, then rename). A file made before is used again without reading the
log. Thumbnails not used for 7 days, and the oldest past 200 MB, are removed; the full copy after an hour. Pictures
over 12000 px a side or 50 M pixels are not decoded. Nothing is sent anywhere.

```json
{"type":"picture","ok":true,"path":"/home/user/.config/herdr-app/flockbook/pictures/00ff00ff00ff00ff-384x240.png","width":384,"height":240}
{"type":"picture","ok":false,"why":"The picture is no longer in the log."}
```

- `width`, `height`: the file's size in pixels.
- `why`: `The picture is no longer in the log.`, `The picture is too large to show.`, `The picture could not be read.`,
  `The picture folder cannot be written.` or `The picture cannot be saved.`, for the person to read.
- A helper without `picture` (its `version` does not list it): the mod shows the count only.

### `commands` (`commands`)

The "/" commands of an agent's terminal, for the list above the reply box: Claude Code, Codex, pi, agy, omp and
grok. Read from files only; no key goes to the agent. Another agent: `commands` is empty (the mod shows no list).

```json
{"type":"commands","agent":"claude","commands":[{"name":"clear","description":"Start a new session with empty context; previous session stays on disk (resumable with /resume)","source":"builtin","hint":"[name]"},{"name":"deploy","description":"Deploy the app","source":"project"},{"name":"model","description":"Set the AI model for Claude Code","source":"builtin","hint":"<model>","args":[{"value":"claude-fable-5-2","label":"Fable 5.2"},{"value":"claude-opus-5-5","label":"Opus 5.5"},{"value":"opus","label":"The latest Opus"}],"screen":true}],"screens":["diff","help","hooks","memory","permissions","plugin","release-notes","rewind","skills","status","tasks","usage"]}
```

- Sources per agent (`agent`), the first one with a name wins:
  - `claude`: built-ins (the ones people use most that the chat can send: `add-dir`, `clear`, `compact`, `context`,
    `effort`, `export`, `init`, `model`, `resume`, `code-review`); `.claude/commands/**/*.md` in the terminal's folder (`project`), then in the user's
    home (`user`); `.claude/skills/<name>/SKILL.md` there and in the home (`skill`; not when its front matter says
    `user-invocable: false`); installed plugins that are not turned off (`enabledPlugins`), their commands and
    skills as `<plugin>:<name>` (`plugin`).
  - `codex`: a short set of its built-ins only (`/model` with the models of its cache). Its skills are not "/"
    commands.
  - `pi`: its built-ins; prompt templates `~/.pi/agent/prompts/*.md` (top level; `user`; the project's load only
    after the project is trusted, so they are left out); skills as `skill:<name>` from the project's `.pi/skills`,
    `.agents/skills` from the terminal's folder up to the repository root, `~/.pi/agent/skills` and `~/.agents/skills`
    (none when its settings say `"enableSkillCommands": false`). Commands of pi's extensions are not in files: not
    listed.
  - `agy`: its built-ins (one row a command; its other names in the description); skills from `~/.gemini/skills`
    and `~/.gemini/antigravity/skills` (`skill`).
  - `omp`: its built-ins only. Its custom commands and skills come from many providers turned on in its settings, so
    they are not read.
  - `grok`: its built-ins; skills (`.grok/skills/<name>/SKILL.md` and `.agents/skills/<name>/SKILL.md`, one level; not
    when its front matter says `user-invocable: false`) and commands (`.grok/commands/*.md`, `.agents/commands/*.md`,
    top level; `project` up to the repository root, `user` in the home), from the terminal's folder up to the
    repository root, then in the home (the nearest wins); skills have the source `skill`. Not read: the Claude and
    Cursor folders and `[skills]` folders of its `config.toml`.
- `description`: the front matter's `description`, else the file's first line; at most 120 characters.
- Each when it says something: `hint`, what may follow the name (`<model>`, `[file]`; for a file, its front matter's
  `argument-hint`); built-ins only: `args`, the values the mod offers after `/<name> `, each `{"value", "label"}` (no
  `label` where the value says it all; the mod also takes plain strings). Fixed lists in the helper: Claude Code's, agy's,
  omp's and grok's `effort`, pi's `thinking`. `model`, per agent (models.rs), where its `/model <value>` switches with no screen:
  - `claude`: its current models' full ids, then the aliases (a table: its list is inside its program), plus ids in
    `~/.claude/settings.json` (`modelSettings`, `availableModels`) and `~/.claude.json`
    `additionalModelOptionsCache`. It also saves the model as the default for new sessions, as its picker does.
  - `codex`: `~/.codex/models_cache.json`, the models its picker lists, in its order (this session only). No cache:
    `/model` takes no value and is in `screens`.
  - `pi`: `provider/id` of the providers it has a key for (`auth.json`, or `apiKey` in `models.json`), from
    `models-store.json` and `models.json`; only those `enabledModels` names when it names some. Another value opens
    pi's picker.
  - `agy`: a table (agy reads its list from its server): its slugs, `gemini-4-argon-medium`; it also saves the
    default.
  - `omp`, `grok`: no value list. omp's `/model` is in `screens`; grok's has a hint and `screen: true`.
  A value list with no hint gets the hint `<model>`. The mod finds a value by any part of its value or label.
  `screen: true`, sent bare
  it opens a screen in the terminal (a picker or a dialog: the chat cannot show it), so it goes out only with a
  value (the mod's row says "needs a value").
- `screens`: the built-ins that open a screen and take no value (`/status`, `/config`). They can never be sent from
  the chat, so they are not in `commands`; their names stay the built-ins' (a file of the same name is not listed).
- A screen command sent bare (the text is exactly `/<name>`, spaces trimmed, no files) is not sent: the mod keeps the
  text and shows a note ("/model opens a menu in the terminal. Add a value, like /model opus."; for a name in
  `screens`: "/status opens a screen in the terminal. Use it there."), and `send` refuses it with `opens_screen`
  (for the phone page and older mods). `/model sonnet` goes out.
- Sorted by name; at most 500. A name has only letters, digits and `-_.:`.
- The mod sends the full name (`send --text "/deploy"`): Claude Code's own "/" menu takes the Enter for a part of a
  name and runs its first match, and pi sends a part of a name to the model as a message. A full name, with or
  without an argument, runs the command in all four (spike).

### `done` (`approve`, `answer`, `send`)

```json
{"result":"sent","type":"done"}
{"message":"the approval on screen is not the one shown","result":"changed","type":"done"}
```

| `result` | Meaning | The mod |
|---|---|---|
| `sent` | The keys or the text went out. | Clears the card or the composer. |
| `changed` | Another card, or none, is on screen now. Nothing was sent. | Reads `card` again. |
| `unconfirmed` | herdr-core did not answer in time. The text or the key may still arrive. | Keeps the composer empty (a retry could send it twice) and says so; an approval shows as `answered`. |
| `no-identity` | Flockbook cannot tell the agent from another program in that terminal (hc: no process, for example under a wrapper script). Nothing was sent; a retry does not help. | Keeps the text or the card, shows `message`. |
| `answered` | `approve` only: this prompt was answered less than 60 s ago (or its key may still arrive) and is still on screen. Nothing was sent. | Shows the note; no buttons. |
| `busy` | `approve` only: another press of a prompt in this terminal (another view, or a double key) was being handled at the same moment. Nothing was sent and nothing is decided. | Keeps the card and its buttons, shows `message` (press again). |
| `opens_screen` | `send` only: the text is a screen command alone (`/model`, `/status`), and its screen would open in the terminal. Nothing was sent. `message` says what to add. | Keeps the text, shows `message`. |
| `box_not_empty` | `send` only: the agent's own input box already has text (the text would go after it: "/" and "/status" make "//status"). Nothing was sent. `message`: "The agent's box has text in it. Clear it in the terminal first. Nothing was sent." | Keeps the text, shows `message`. |
| `failed` | It did not go out. `message` says why. | Keeps the text or the card, shows `message`. |

`send` reads the screen right before it types. Where it finds the agent's input box and the box has text, it sends
nothing (`box_not_empty`). The box per agent (queue.rs `box_has_text`): Claude Code, the rows after "❯" between the
last two rules (its placeholder `Try "…"` or "Press up to edit queued messages" counts as empty; with prompt
suggestions on, its default, a suggested prompt stands dim in the empty box and the screen's text has no dim, so
`send` looks once at the terminal's first paint, watch only: the same text, all dim, with the cursor at the box's
start is a suggestion and counts as empty; typed text, or no clear answer in 0.5 s, counts as text); Codex, the last
"›" row ("Ask Codex to do anything" is empty); pi, the rows between the last two rules; agy, "> " between the last
two rules (a mode's note "… (shift+tab to cycle)" is empty); Grok Build, "│ ❯" inside the last "╭ … ╰" box. Another
agent, a screen it cannot read, or a screen where the box is not found (a dialog, a menu): it sends as before, so a
doubt never blocks a message (but then the text may still go after what is in the box).

`approve` reads the screen again right before the keys and sends only while the box on screen is
still `request` (the app's `respondIfOpen`). Claude and agy: `--allow` sends `1` (allow once),
`--deny` sends Esc. Grok: Enter on "Yes, proceed", or Down then Enter on "No, reject", each key
checked against the focus. One answer per prompt: the claim is a file in `answered/` next to the
cache file, made before the key. It names the prompt by its screen id and by its tool and command,
so a box re-wrapped by a resize is the same prompt. It goes only when a screen read that worked shows
no approval box or a box with another command (a failed read keeps it), or after 60 s. A claim whose
key is `unconfirmed` lasts while the agent stays blocked.

`answer --answers` is one object per question, in order:
`[{"picks":[1]}, {"picks":[0,2]}, {"picks":[],"other":"my own answer"}]`. `picks` are option
indexes from 0; `other` is free text.

`send --file` names a file that the text already mentions by its path. For a terminal on this
machine the text goes as it is.

## Changing this protocol

- Adding a field or a line type keeps version 1: the mod ignores what it does not know.
- Removing or renaming a field, or changing what one means, raises `protocol`. The mod and the
  sidecar then ship together.
