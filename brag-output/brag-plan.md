# Flockbook Resources brag plan

**What it is:** Flockbook's new Resources panel (v0.15, ⌘⇧R): one list of the docs, artifacts, PRs, commands and links an agent pointed you to in its conversation, in the Herdr app mod and the Mac app.
**Angle:** an agent's replies are full of links and paths you need later; Resources keeps them in one list beside the chat.
**Hook:** the conversation scrolls past fast; everything except the 13 things it pointed to dims. "Your agent pointed you to 13 things." → "Resources keeps them in one list." / "New in Flockbook v0.15 ⌘⇧R". No logo intro (owner, 12-02): the video opens on the feature.
**Tone:** polished, calm, dark (the app's own grey theme, Inter + JetBrains Mono).
**Format:** landscape 1920×1080, 30 fps, 32.2 s. The scenes are written in seconds and cut on the track's beat (147 BPM, 0.408 s).

| Video | Composition | Scene | On screen |
|---|---|---|---|
| 0–4.9 s | 0–5 | Hook | The atlas importer conversation scrolls by; its links, paths and commands stay lit while the rest dims. "Your agent pointed you to 13 things." → "Resources keeps them in one list." / "New in Flockbook v0.15 ⌘⇧R" |
| 4.9–8.6 s | 5–7.5 | Links arrive | On the track's drop, one live window rises (sidebar hidden, as in preview-resources.png). The agent's last turn streams in: a PR, an RFC, a localhost page, a dry-run command. The Resources button's badge pops "4". "Agents link you to docs, PRs, commands." |
| 8.6–12.2 s | 7.5–10 | Open | Click the button; the window opens right of the chat, which does not move; groups fill row by row, new ones marked. "All of them, one shortcut away." ⌘⇧R |
| 12.2–16.3 s | 10–12.5 | Read a doc | Click "Harvest CSV format": the Markdown file opens in its app, rendered; the pointer closes it. "Click a doc to read it." |
| 16.3–20.4 s | 12.5–15 | Open a link | The list scrolls; click "localhost:8080": the browser opens the Atlas imports page; the pointer closes it. "Links open in your browser." |
| 20.4–23.3 s | 15–17 | Copy | Click the command row: "Copied." under it. "Click a command to copy it." |
| 23.3–27.8 s | 17–19.5 | Show in chat | Hover the issue row (#84); click Show in chat; the camera pulls back to the whole window and the chat scrolls more than a screen up to the message that named it. "Jump back to where it was said." |
| 27.8–32.2 s | 19.5–23.5 | Outro | The flock forms a V. "Everything the session touched." Flockbook · github.com/minchenlee/flockbook · "Resources (⌘⇧R) in the Herdr app mod and the Mac app · v0.15 / Free · MIT · Unofficial, not affiliated with Herdr" |

**What opens where (as the product does it):** resources.js openPlan/openItem and the Mac app's ResourcesPanel open an http(s) link in the default browser and a doc (md, html, pdf, png, svg) in the app the system gives it (`open` / `xdg-open`, NSWorkspace); Flockbook has no reader of its own. So the doc and the page appear in plain, unbranded windows of another app (light, with a title bar), not inside Flockbook. Their content (the CSV format doc, the localhost imports page) is illustrative demo data.
**Source material:** the window is rebuilt in HTML from the mod's own values: colours from `herdr-app/themes/flockbook.json`; the Resources window's sizes, groups, row layout, new-item dots, hover actions (Show in chat, Copy, Remove from list), "Copied." note and placement (right of the reading column, chat unmoved) from `herdr-app/mods/flockbook/resources.js`; the button and its badge from `top.js`; icons from `mods/flockbook/icons`; the spring from `state.js`. Command titles follow `Sources/HerdrKit/ResourcesScan.swift` (the line before the command). Show in chat scrolls the message to the top, as `chat.js` jumpTo does (no highlight). `herdr-app/preview-resources.png` was the reference for layout and text. All data is the repo's demo data (fbdemo-coop/atlas); the hook's longer conversation is illustrative.
**Camera:** the window is laid out at 2.5× (CSS zoom) and filmed in perspective with a focus band, close on the detail in use, small tilts, pulling back between subjects. Frames captured at 2× and scaled down.
**Timing:** `work/timemap.json` maps the track's beats in the video to the composition: hook and end card at about normal speed, product scenes about 1.5× slower so each click and its result can be followed.
**Sound:** `work/soundtrack.py`. Music only, no effects (owner, 12-02): "Electronic" by sub_clair (Pixabay), chosen by the owner (work/track/, not committed), 147 BPM (73.5 felt), first beat at 0.802 s. Video 0–27.76 s is the track from 8.965 s, so its drop (13.86 s) lands on the window rising (4.9 s); at 27.76 s, the end card and a bar line of the track (36.72 s), it cuts (12 ms crossfade) to the track's last bar (141.21 s) and plays to its end.
