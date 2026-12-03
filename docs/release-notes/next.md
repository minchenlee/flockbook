<!-- Each user-visible change adds one line here, in the same branch. At release this file becomes vX.Y.Z.md. -->
## What's New in vX.Y.Z

One short line: what this release is about.

### ✨ New

- The chat shows the pictures in a conversation as thumbnails (yours, and those tools gave back, also Grok and agy picture files); click one to see it large in the app (← and → for the others, Esc to close); right-click "Open picture" opens the original in your default app.
- Search a chat: ⌘F finds a word in the whole conversation (your messages, replies and notes, case-insensitive), jumps to each match and marks it. ↑ / Enter go to the older match, ↓ / ⇧Enter to the newer; "3 / 120" counts from the top; Esc goes back to where you were.
- Mac app: chat search as in the Herdr mod. ⌘F opens a find bar at the top of the Resources column; ↑ / Enter / ⌘G go to the older match, ↓ / ⇧Enter / ⇧⌘G to the newer; a match far up opens it in place with "Back to newest". On another machine it searches the part of the chat read so far ("Searching the loaded part").
- Mac app: chat pictures as in the Herdr mod. Thumbnails under a folded tool group are small (48 pt high) and grow when it opens; a click opens a picture in the app over a dark backdrop (← → for the others in the message, "2 / 5", Esc or a click beside it to close). Right-click "Open picture" opens the original in your default app. It replaces Quick Look.
- Herdr mod: the Chat and Resources screens can go into a layout of your own as single blocks (`{"mod": "flockbook", "props": {"view": "chat"}}` or `"resources"`); each has a card folder for the Herdr gallery. They follow the tab you show; Resources says when the helper is missing.

### 🔒 Security

### 🐛 Bug Fixes

### ⚙️ Changes

- Herdr mod: the chat, Needs you and the Resources badge ask the helper only while they are on screen, also in a layout that holds them in a stack of its own. A chat behind another screen no longer reads its agent's conversation every 2 s or marks it as seen.
- Chat search is about 1.8 times faster on a large log (60 MB), and opening a chat and approval cards about 1.3 times.
