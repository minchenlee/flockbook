# Flockbook Resources brag plan

**What it is:** Flockbook's new Resources panel (v0.15, ⌘⇧R): one list of the docs, artifacts, PRs, commands and links an agent pointed you to in its conversation, in the Herdr app mod and the Mac app.
**Angle:** an agent's replies are full of links and paths you need later; Resources keeps them in one list beside the chat.
**Hook:** the conversation scrolls past fast; everything except the 13 things it pointed to dims. "Your agent pointed you to 13 things." → "Now find them."
**Tone:** polished, calm, dark (the app's own grey theme, Inter + JetBrains Mono).
**Format:** landscape 1920×1080, 30 fps, 26.5 s. 120 BPM (beat = 0.5 s), every scene change on a beat.

| Video | Composition | Scene | On screen |
|---|---|---|---|
| 0–4 s | 0–4 | Hook | The atlas importer conversation scrolls by; its links, paths and commands stay lit while the rest dims. "Your agent pointed you to 13 things." → "Now find them." |
| 4–8 s | 4–8 | Reveal | The icon's parts rise straight up. "Flockbook. A reading view for your Herdr coding agents." Pill: "New: Resources v0.15". |
| 8–12 s | 8–10.5 | Links arrive | One live window rises (sidebar hidden, as in preview-resources.png). The agent's last turn streams in: a PR, an RFC, a localhost page, a dry-run command. The Resources button's badge pops "4". "Agents link you to docs, PRs, commands." |
| 12–15.5 s | 10.5–13 | Open | The pointer clicks the button; the window opens right of the chat, which does not move; groups fill row by row, new ones marked; the list scrolls. "Resources keeps them in one list." ⌘⇧R |
| 15.5–18.5 s | 13–15 | Copy | Click the command row: "Copied." under it. "Click a command to copy it." |
| 18.5–23 s | 15–18 | Show in chat | Hover the issue row (#84): its actions show; click Show in chat; the chat scrolls the message that named it to the top. "Jump back to where it was said." |
| 23–26.5 s | 18–21.5 | Outro | The flock forms a V. "Everything the session touched." Flockbook · github.com/minchenlee/flockbook · "Resources (⌘⇧R) in the Herdr app mod and the Mac app · v0.15 / Free · MIT · Unofficial, not affiliated with Herdr" |

**Source material:** the window is rebuilt in HTML from the mod's own values: colours from `herdr-app/themes/flockbook.json`; the Resources window's sizes, groups, row layout, new-item dots, hover actions (Show in chat, Copy, Remove from list), "Copied." note and placement (right of the reading column, chat unmoved) from `herdr-app/mods/flockbook/resources.js`; the button and its badge from `top.js`; icons from `mods/flockbook/icons`; the spring from `state.js`. Command titles follow `Sources/HerdrKit/ResourcesScan.swift` (the line before the command). Show in chat scrolls the message to the top, as `chat.js` jumpTo does (no highlight). `herdr-app/preview-resources.png` was the reference for layout and text. All data is the repo's demo data (fbdemo-coop/atlas); the hook's longer conversation is illustrative.
**Camera:** the window is laid out at 2.5× (CSS zoom) and filmed in perspective with a focus band, close on the detail in use, small tilts, pulling back between subjects. Frames captured at 2× and scaled down.
**Timing:** `work/timemap.json` maps video beats to the composition: hook, logo and end card at normal speed, product scenes about 1.5× slower so each click and its result can be followed.
**Sound:** `work/soundtrack.py`. Music is a synthesised placeholder at 120 BPM (the Pixabay track used last time is not in the repo or on Drive). Effects are the owner's sound pack from Drive (`work/sfx44`, not committed): swoop, emblem, popover, swish, appear, tab, dot, thock, drawer, tally, stack, glide, check, arrive, hint, each placed so its loudest moment lands on the event.
