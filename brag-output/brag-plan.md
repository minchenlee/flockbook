# Flockbook Resources brag plan

**What it is:** Flockbook's new Resources panel (v0.15, ⌘⇧R): one list of the docs, artifacts, PRs, commands and links an agent pointed you to in its conversation, in the Herdr app mod and the Mac app.
**Angle:** an agent's replies are full of links and paths you need later; Resources keeps them in one list beside the chat.
**Hook:** the conversation scrolls past fast; everything except the 13 things it pointed to dims. "Your agent pointed you to 13 things." → "Resources keeps them in one list." / "New in Flockbook v0.15 ⌘⇧R". No logo intro (owner, 12-02): the video opens on the feature.
**Tone:** polished, calm, dark (the app's own grey theme, Inter + JetBrains Mono).
**Format:** landscape 1920×1080, 30 fps, 31.5 s. 120 BPM (beat = 0.5 s), every scene change on a beat.

| Video | Composition | Scene | On screen |
|---|---|---|---|
| 0–5 s | 0–5 | Hook | The atlas importer conversation scrolls by; its links, paths and commands stay lit while the rest dims. "Your agent pointed you to 13 things." → "Resources keeps them in one list." |
| 5–9 s | 5–7.5 | Links arrive | One live window rises (sidebar hidden, as in preview-resources.png). The agent's last turn streams in: a PR, an RFC, a localhost page, a dry-run command. The Resources button's badge pops "4". "Agents link you to docs, PRs, commands." |
| 9–13 s | 7.5–10 | Open | Click the button; the window opens right of the chat, which does not move; groups fill row by row, new ones marked. "All of them, one shortcut away." ⌘⇧R |
| 13–17 s | 10–12.5 | Read a doc | Click "Harvest CSV format": the Markdown file opens in its app, rendered; the pointer closes it. "Click a doc to read it." |
| 17–21 s | 12.5–15 | Open a link | The list scrolls; click "localhost:8080": the browser opens the Atlas imports page; the pointer closes it. "Links open in your browser." |
| 21–24 s | 15–17 | Copy | Click the command row: "Copied." under it. "Click a command to copy it." |
| 24–28 s | 17–19.5 | Show in chat | Hover the issue row (#84): its actions show; click Show in chat; the chat scrolls the message that named it to the top. "Jump back to where it was said." |
| 28–31.5 s | 19.5–23 | Outro | The flock forms a V. "Everything the session touched." Flockbook · github.com/minchenlee/flockbook · "Resources (⌘⇧R) in the Herdr app mod and the Mac app · v0.15 / Free · MIT · Unofficial, not affiliated with Herdr" |

**What opens where (as the product does it):** resources.js openPlan/openItem and the Mac app's ResourcesPanel open an http(s) link in the default browser and a doc (md, html, pdf, png, svg) in the app the system gives it (`open` / `xdg-open`, NSWorkspace); Flockbook has no reader of its own. So the doc and the page appear in plain, unbranded windows of another app (light, with a title bar), not inside Flockbook. Their content (the CSV format doc, the localhost imports page) is illustrative demo data.
**Source material:** the window is rebuilt in HTML from the mod's own values: colours from `herdr-app/themes/flockbook.json`; the Resources window's sizes, groups, row layout, new-item dots, hover actions (Show in chat, Copy, Remove from list), "Copied." note and placement (right of the reading column, chat unmoved) from `herdr-app/mods/flockbook/resources.js`; the button and its badge from `top.js`; icons from `mods/flockbook/icons`; the spring from `state.js`. Command titles follow `Sources/HerdrKit/ResourcesScan.swift` (the line before the command). Show in chat scrolls the message to the top, as `chat.js` jumpTo does (no highlight). `herdr-app/preview-resources.png` was the reference for layout and text. All data is the repo's demo data (fbdemo-coop/atlas); the hook's longer conversation is illustrative.
**Camera:** the window is laid out at 2.5× (CSS zoom) and filmed in perspective with a focus band, close on the detail in use, small tilts, pulling back between subjects. Frames captured at 2× and scaled down.
**Timing:** `work/timemap.json` maps video beats to the composition: hook and end card at normal speed, product scenes about 1.5× slower so each click and its result can be followed.
**Sound:** `work/soundtrack.py`. Music is a synthesised placeholder at 120 BPM (the Pixabay track used last time is not in the repo or on Drive). Effects are the owner's sound pack from Drive (`work/sfx44`, not committed): swoop, popover, swish, appear, tab, dot, thock, drawer, tally, stack, glide, check, arrive, hint, each placed so its loudest moment lands on the event.
