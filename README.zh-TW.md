# Flockbook

[English](README.md) · **繁體中文** · [简体中文](README.zh-CN.md) · [日本語](README.ja.md) · [한국어](README.ko.md) · [Français](README.fr.md) · [Deutsch](README.de.md) · [Español](README.es.md) · [Русский](README.ru.md)

> **非官方專案。** Flockbook 與 Herdr, Inc. 沒有任何關係，也沒有得到它的背書或支援。它只使用 Herdr 公開的 API。

Agent 的終端機充滿雜訊。Flockbook 把雜訊拿掉，讓你輕鬆讀懂 [Herdr](https://herdr.dev) 裡的每個 agent，很快找到它們動過的東西。在同一個地方看每個 agent 做了什麼、哪一個在等你，並直接回覆。

它有兩種形式：**Herdr app 的 layout 和 mod**（macOS 和 Linux，新功能都先做在這裡），以及**原生 macOS app**。

**由 AI 打造。** Flockbook 的程式由 AI coding agent 撰寫：Claude Code 寫程式，另一個 AI 審查者（Codex 或 Claude）檢查每個改動。由一位真人決定方向、測試 app，並審閱每個改動。

這份是精簡翻譯。完整的安裝細節、隱私說明和貢獻方式，請看[英文 README](README.md)。

<picture>
  <source media="(prefers-color-scheme: light)" srcset="herdr-app/preview-chat-light.png">
  <img src="herdr-app/preview-chat.png" alt="Herdr app 裡的 Flockbook：側邊欄、帶有工具標籤的對話和回覆框" width="800">
</picture>

## 亮點

### 把每個 agent 讀成一段對話，直接在裡面回覆

每個跑著 agent 的 Herdr 分頁，都會顯示成聊天畫面，不再是吵雜的終端機。

- 回覆以 Markdown 呈現，含程式碼框和表格。工具呼叫會收成簡短的標籤，你看到的是 agent 說了什麼、做了什麼，而不是它印出的每一行。
- 權限請求或提問會變成回覆框上方的卡片。點一下或按數字鍵就能回答，不用打開終端機。
- 離開 5 分鐘以上再回來，**Since you left** 卡片會告訴你離開多久、來了幾則訊息，以及紀錄裡發生了什麼。
- **Needs you** 列出所有 space 裡正在等你的 agent。
- 支援 Claude Code、Codex、Grok Build、Cursor、pi、oh-my-pi 和 Antigravity CLI。

### 用手機回覆你的 agent

打開**手機頁**，就能在手機上讀 agent 的對話、允許或回答它們的請求，也能直接回覆。

- 透過 Tailscale 連線，只有你自己的裝置連得到。
- agent 需要你時可以通知你。
- 預設關閉，在 Flockbook 設定裡打開。

## 快速開始

**請 agent 幫你裝**（推薦）。在 Herdr app 裡，把這段話交給任何一個 agent（Claude Code、Codex……）：

```text
Read ~/.config/herdr-app/AGENTS.md, then add this layout: https://github.com/minchenlee/flockbook/tree/main/herdr-app
```

Agent 會照 Herdr 分享 layout 的官方步驟做：讀 [`herdr-app/RECIPE.md`](herdr-app/RECIPE.md)，告訴你這個 mod 會執行哪些程式，然後安裝 layout、mod 和它的 helper。

**或用一行指令**（macOS 或 Linux）：

```sh
curl -fsSL https://github.com/minchenlee/flockbook/releases/latest/download/install.sh | sh
```

接著在 Herdr app 裡執行 `layout.switch {"name": "flockbook"}`。按 `ctrl-shift-l` 可以切回你原本的 layout。想先看會做哪些事，在 `sh` 後面加上 `-s -- --dry-run`，這樣不會寫入任何檔案。

安裝程式不會覆蓋你原有的東西：如果已經有不是它放的 flockbook layout、mod 或主題，它會停下來，什麼都不寫。

## 快捷鍵

| 按鍵 | 功能 |
| --- | --- |
| `⌘B` | 顯示或隱藏側邊欄 |
| `⌘K` | 指令面板 |
| `⌘⇧I` | Needs you |
| `⌘J` | 前往下一個在等你的 agent |
| `⌘.` | 停止 agent 的這一輪 |
| `⌘⇧\` | Overview |
| `⌘⇧H` | History（需開啟 History 設定） |
| `⌘⇧R` | Resources |
| `⌘F` / `⌘G` / `⌘⇧G` | 在對話中搜尋、下一個、上一個 |
| `` ⌃` `` | 打開 agent 的終端機 |
| `⌘1` … `⌘9` | 切到第幾個分頁 |
| `⌘⇧,` | Flockbook 設定 |

安裝程式只會加入你還沒用到的按鍵。

## 移除

```sh
~/.config/herdr-app/flockbook/bin/flockbook-modfeed uninstall --dry-run   # 先看會移除什麼
~/.config/herdr-app/flockbook/bin/flockbook-modfeed uninstall
```

它會移除安裝時寫入的檔案，並保留你之後改過的檔案。完整步驟見 [herdr-app/README.md](herdr-app/README.md#uninstall)。

## Flockbook for Mac

原生 macOS app（macOS 15 以上），在 Herdr app 之外提供同樣的閱讀畫面，還有透過 Tailscale 的手機遠端存取、手機通知、排隊訊息和內嵌終端機。

**[下載 macOS 版](https://github.com/minchenlee/flockbook/releases/tag/v0.16.0)** · [網站](https://flockbook.mclee.dev) · [功能說明](docs/mac-app.md)

## 隱私

Flockbook 在你的電腦上執行，讀取本機的 agent 對話紀錄，沒有任何遙測。它只在檢查更新時連網（可關閉），以及在你打開遠端存取或手機通知時連網。細節見[英文 README 的 Privacy](README.md#privacy)。

**Summaries**（摘要）預設關閉。打開後，helper 會在本機 agent 每完成一輪時執行一次 coding agent 的程式（Claude Code、Codex 或 pi），把你的最後一則訊息和 agent 回覆的結尾交給它，由它以你的帳號送到它的模型供應商。

## 授權

MIT。見 [LICENSE](LICENSE) 和 [THIRD_PARTY_NOTICES.md](THIRD_PARTY_NOTICES.md)。
