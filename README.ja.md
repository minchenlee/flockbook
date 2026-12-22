# Flockbook

[English](README.md) · [繁體中文](README.zh-TW.md) · [简体中文](README.zh-CN.md) · **日本語** · [한국어](README.ko.md) · [Français](README.fr.md) · [Deutsch](README.de.md) · [Español](README.es.md) · [Русский](README.ru.md)

> **非公式。** Flockbook は Herdr, Inc. とは関係がなく、その承認やサポートも受けていません。Herdr の公開 API だけを使っています。

エージェントのターミナルはノイズだらけです。Flockbook はそのノイズを取り除き、[Herdr](https://herdr.dev) のエージェントを楽に読めるようにし、エージェントが触ったものをすぐ見つけられるようにします。各エージェントが何をしたか、どれがあなたを待っているかを一か所で確認し、そのまま返信できます。

形は 2 つあります。**Herdr app 用のレイアウトと mod**（macOS と Linux。新機能はまずこちらに入ります）と、**ネイティブの macOS アプリ**です。

**AI で作っています。** Flockbook のコードは AI コーディングエージェントが書いています。Claude Code がコードを書き、別の AI レビュアー（Codex または Claude）が変更を一つずつ確認します。方向を決め、アプリを試し、すべての変更をレビューするのは人間です。

これは要約版の翻訳です。インストールの詳細、プライバシー、コントリビュートの方法は[英語の README](README.md) を読んでください。

<picture>
  <source media="(prefers-color-scheme: light)" srcset="herdr-app/preview-chat-light.png">
  <img src="herdr-app/preview-chat.png" alt="Herdr app の Flockbook：サイドバー、ツールのチップが付いた会話、返信ボックス" width="800">
</picture>

## ハイライト

### すべてのエージェントを会話として読み、そこで返信する

エージェントが動いている Herdr のタブは、うるさいターミナルではなくチャットとして表示されます。

- 返信はコードブロックや表を含む Markdown で表示されます。ツール呼び出しは短いチップにまとまるので、出力の全行ではなく、エージェントが何を言い、何をしたかが分かります。
- 権限の確認や質問は、返信ボックスの上にカードとして出ます。ターミナルを開かずに、クリックか数字キーで答えられます。
- 5 分以上離れて戻ると、**Since you left** カードが、離れていた時間、届いたメッセージの数、ログに残ったことを伝えます。
- **Needs you** には、すべての space で待っているエージェントが並びます。
- Claude Code、Codex、Grok Build、Cursor、pi、oh-my-pi、Antigravity CLI に対応しています。

### スマートフォンからエージェントに答える

**Phone page** をオンにすると、スマートフォンでエージェントを読み、許可や回答をし、返信できます。

- Tailscale を通るので、届くのは自分のデバイスだけです。
- エージェントがあなたを必要としたときに通知できます。
- 初期設定ではオフです。Flockbook の設定でオンにします。

## クイックスタート

**エージェントに頼む**（おすすめ）。Herdr app で、どのエージェント（Claude Code、Codex など）にでも次の文を渡します。

```text
Read ~/.config/herdr-app/AGENTS.md, then add this layout: https://github.com/minchenlee/flockbook/tree/main/herdr-app
```

エージェントは、共有レイアウトのための Herdr 公式の手順に従います。[`herdr-app/RECIPE.md`](herdr-app/RECIPE.md) を読み、mod が何を実行するかを伝えてから、レイアウト、mod、ヘルパーをインストールします。

**または 1 行で**（macOS または Linux）：

```sh
curl -fsSL https://github.com/minchenlee/flockbook/releases/latest/download/install.sh | sh
```

そのあと Herdr app で `layout.switch {"name": "flockbook"}` を実行します。`ctrl-shift-l` で元のレイアウトに戻れます。先に何をするか確かめたいときは、`sh` のあとに `-s -- --dry-run` を付けてください。何も書き込みません。

インストーラーは既存のものを上書きしません。自分が置いたのではない flockbook という名前のレイアウト、mod、テーマがあると、何も書かずに止まります。

## キー

| キー | 動作 |
| --- | --- |
| `⌘B` | サイドバーの表示・非表示 |
| `⌘K` | コマンドパレット |
| `⌘⇧I` | Needs you |
| `⌘J` | あなたを待っている次のエージェントへ |
| `⌘.` | エージェントのターンを停止 |
| `⌘⇧\` | Overview |
| `⌘⇧H` | History（History の設定がオンのとき） |
| `⌘⇧R` | Resources |
| `⌘F` / `⌘G` / `⌘⇧G` | 会話内を検索、次へ、前へ |
| `` ⌃` `` | エージェントのターミナル |
| `⌘1` … `⌘9` | タブに移動 |
| `⌘⇧,` | Flockbook の設定 |

インストーラーは、まだ使っていないキーだけを追加します。

## アンインストール

```sh
~/.config/herdr-app/flockbook/bin/flockbook-modfeed uninstall --dry-run   # 何を消すか確認
~/.config/herdr-app/flockbook/bin/flockbook-modfeed uninstall
```

インストールが書いたものを取り除き、あとで変更したファイルは残します。すべての手順は [herdr-app/README.md](herdr-app/README.md#uninstall) にあります。

## Flockbook for Mac

ネイティブの macOS アプリ（macOS 15 以降）です。Herdr app の外で同じ読みやすい画面を使え、Tailscale 経由のスマートフォンからのリモートアクセス、通知、メッセージのキュー、組み込みターミナルもあります。

**[macOS 版をダウンロード](https://github.com/minchenlee/flockbook/releases/tag/v0.16.0)** · [ウェブサイト](https://flockbook.mclee.dev) · [機能の説明](docs/mac-app.md)

## プライバシー

Flockbook はあなたのコンピューターの上で動き、ローカルにあるエージェントのセッションログを読みます。テレメトリーはありません。ネットワークに出るのは、更新の確認（オフにできます）と、リモートアクセスや通知をオンにしたときだけです。詳しくは[英語の README の Privacy](README.md#privacy) を見てください。

**Summaries**（要約）は初期設定ではオフです。オンにすると、このマシンのエージェントがターンを終えるたびに、ヘルパーがコーディングエージェントのプログラム（Claude Code、Codex または pi）を一度実行し、あなたの最後のメッセージとエージェントの返信の末尾を渡します。そのプログラムが、あなたのアカウントでモデルの提供元に送ります。

## ライセンス

MIT。[LICENSE](LICENSE) と [THIRD_PARTY_NOTICES.md](THIRD_PARTY_NOTICES.md) を見てください。
