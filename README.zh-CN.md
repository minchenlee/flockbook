# Flockbook

[English](README.md) · [繁體中文](README.zh-TW.md) · **简体中文** · [日本語](README.ja.md) · [한국어](README.ko.md) · [Français](README.fr.md) · [Deutsch](README.de.md) · [Español](README.es.md) · [Русский](README.ru.md)

> **非官方项目。** Flockbook 与 Herdr, Inc. 没有任何关系，也没有得到它的认可或支持。它只使用 Herdr 公开的 API。

Agent 的终端里全是噪音。Flockbook 把噪音去掉，让你轻松读懂 [Herdr](https://herdr.dev) 里的每个 agent，很快找到它们改动过的东西。在同一个地方看每个 agent 做了什么、哪一个在等你，并直接回复。

它有两种形式：**Herdr app 的 layout 和 mod**（macOS 和 Linux，新功能都先做在这里），以及**原生 macOS app**。

**由 AI 打造。** Flockbook 的代码由 AI 编程 agent 编写：Claude Code 写代码，另一个 AI 审查者（Codex 或 Claude）检查每个改动。由一位真人决定方向、测试 app，并审阅每个改动。

这是精简翻译。完整的安装细节、隐私说明和贡献方式，请看[英文 README](README.md)。

<picture>
  <source media="(prefers-color-scheme: light)" srcset="herdr-app/preview-chat-light.png">
  <img src="herdr-app/preview-chat.png" alt="Herdr app 里的 Flockbook：侧边栏、带有工具标签的对话和回复框" width="800">
</picture>

## 亮点

### 把每个 agent 读成一段对话，直接在里面回复

每个运行着 agent 的 Herdr 标签页，都会显示成聊天界面，不再是嘈杂的终端。

- 回复以 Markdown 呈现，包括代码框和表格。工具调用会收成简短的标签，你看到的是 agent 说了什么、做了什么，而不是它打印的每一行。
- 权限请求或提问会变成回复框上方的卡片。点一下或按数字键就能回答，不用打开终端。
- 离开 5 分钟以上再回来，**Since you left** 卡片会告诉你离开了多久、来了几条消息，以及日志里发生了什么。
- **Needs you** 列出所有 space 中正在等你的 agent。
- 支持 Claude Code、Codex、Grok Build、Cursor、pi、oh-my-pi 和 Antigravity CLI。

### 用手机回复你的 agent

打开**手机页面**，就能在手机上阅读 agent 的对话、允许或回答它们的请求，也能直接回复。

- 通过 Tailscale 连接，只有你自己的设备能访问。
- agent 需要你时可以通知你。
- 默认关闭，在 Flockbook 设置里打开。

## 快速开始

**让 agent 帮你装**（推荐）。在 Herdr app 里，把这段话交给任意一个 agent（Claude Code、Codex……）：

```text
Read ~/.config/herdr-app/AGENTS.md, then add this layout: https://github.com/minchenlee/flockbook/tree/main/herdr-app
```

Agent 会按照 Herdr 分享 layout 的官方步骤操作：读取 [`herdr-app/RECIPE.md`](herdr-app/RECIPE.md)，告诉你这个 mod 会运行哪些程序，然后安装 layout、mod 和它的 helper。

**或者用一行命令**（macOS 或 Linux）：

```sh
curl -fsSL https://github.com/minchenlee/flockbook/releases/latest/download/install.sh | sh
```

然后在 Herdr app 里运行 `layout.switch {"name": "flockbook"}`。按 `ctrl-shift-l` 可以切回你原来的 layout。想先看看会做哪些事，在 `sh` 后面加上 `-s -- --dry-run`，这样不会写入任何文件。

安装程序不会覆盖你已有的东西：如果已经有不是它放的 flockbook layout、mod 或主题，它会停下来，什么都不写。

## 快捷键

| 按键 | 功能 |
| --- | --- |
| `⌘B` | 显示或隐藏侧边栏 |
| `⌘K` | 命令面板 |
| `⌘⇧I` | Needs you |
| `⌘J` | 前往下一个在等你的 agent |
| `⌘.` | 停止 agent 的这一轮 |
| `⌘⇧\` | Overview |
| `⌘⇧H` | History（需开启 History 设置） |
| `⌘⇧R` | Resources |
| `⌘F` / `⌘G` / `⌘⇧G` | 在对话中搜索、下一个、上一个 |
| `` ⌃` `` | 打开 agent 的终端 |
| `⌘1` … `⌘9` | 切换到第几个标签页 |
| `⌘⇧,` | Flockbook 设置 |

安装程序只会添加你还没用到的按键。

## 卸载

```sh
~/.config/herdr-app/flockbook/bin/flockbook-modfeed uninstall --dry-run   # 先看会移除什么
~/.config/herdr-app/flockbook/bin/flockbook-modfeed uninstall
```

它会移除安装时写入的文件，并保留你之后改过的文件。完整步骤见 [herdr-app/README.md](herdr-app/README.md#uninstall)。

## Flockbook for Mac

原生 macOS app（macOS 15 及以上），在 Herdr app 之外提供同样的阅读界面，还有通过 Tailscale 的手机远程访问、手机通知、排队消息和内嵌终端。

**[下载 macOS 版](https://github.com/minchenlee/flockbook/releases/tag/v0.16.0)** · [网站](https://flockbook.mclee.dev) · [功能说明](docs/mac-app.md)

## 隐私

Flockbook 在你的电脑上本地运行，读取本机的 agent 对话日志，没有任何遥测。它只在检查更新时联网（可关闭），以及在你打开远程访问或手机通知时联网。详情见[英文 README 的 Privacy](README.md#privacy)。

**Summaries**（摘要）默认关闭。打开后，helper 会在本机 agent 每完成一轮时运行一次编程 agent 的程序（Claude Code、Codex 或 pi），把你的最后一条消息和 agent 回复的结尾交给它，由它以你的账号发送到它的模型提供商。

## 许可证

MIT。见 [LICENSE](LICENSE) 和 [THIRD_PARTY_NOTICES.md](THIRD_PARTY_NOTICES.md)。
