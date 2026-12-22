# Flockbook

[English](README.md) · [繁體中文](README.zh-TW.md) · [简体中文](README.zh-CN.md) · [日本語](README.ja.md) · **한국어** · [Français](README.fr.md) · [Deutsch](README.de.md) · [Español](README.es.md) · [Русский](README.ru.md)

> **비공식 프로젝트입니다.** Flockbook은 Herdr, Inc.와 관련이 없으며 Herdr, Inc.의 보증이나 지원을 받지 않습니다. Herdr의 공개 API만 사용합니다.

에이전트 터미널은 잡음으로 가득합니다. Flockbook은 그 잡음을 걷어 내서 [Herdr](https://herdr.dev) 에이전트를 편하게 읽고, 에이전트가 건드린 것을 빨리 찾게 해 줍니다. 각 에이전트가 무엇을 했는지, 어느 에이전트가 당신을 기다리는지 한곳에서 보고 바로 답할 수 있습니다.

두 가지 형태가 있습니다. **Herdr app용 레이아웃과 mod**(macOS와 Linux, 새 기능은 여기에 먼저 들어옵니다)와 **네이티브 macOS 앱**입니다.

**AI로 만들었습니다.** Flockbook의 코드는 AI 코딩 에이전트가 씁니다. Claude Code가 코드를 쓰고, 별도의 AI 리뷰어(Codex 또는 Claude)가 모든 변경을 확인합니다. 방향을 정하고, 앱을 테스트하고, 모든 변경을 검토하는 것은 사람입니다.

이 문서는 요약 번역입니다. 설치 세부 사항, 개인정보, 기여 방법은 [영어 README](README.md)를 보세요.

<picture>
  <source media="(prefers-color-scheme: light)" srcset="herdr-app/preview-chat-light.png">
  <img src="herdr-app/preview-chat.png" alt="Herdr app의 Flockbook: 사이드바, 도구 칩이 있는 대화, 답장 상자" width="800">
</picture>

## 주요 기능

### 모든 에이전트를 대화로 읽고, 그 자리에서 답하기

에이전트가 실행 중인 Herdr 탭은 시끄러운 터미널 대신 채팅으로 보입니다.

- 답변은 코드 상자와 표가 있는 Markdown으로 보입니다. 도구 호출은 짧은 칩으로 접혀서, 출력된 모든 줄이 아니라 에이전트가 무엇을 말하고 무엇을 했는지가 보입니다.
- 권한 요청이나 질문은 답장 상자 위에 카드로 나타납니다. 터미널을 열지 않고 클릭이나 숫자 키로 답할 수 있습니다.
- 5분 이상 자리를 비웠다 돌아오면 **Since you left** 카드가 얼마나 비웠는지, 메시지가 몇 개 왔는지, 로그에 무엇이 남았는지 알려 줍니다.
- **Needs you**는 모든 space에서 당신을 기다리는 에이전트를 보여 줍니다.
- Claude Code, Codex, Grok Build, Cursor, pi, oh-my-pi, Antigravity CLI를 지원합니다.

### 휴대폰에서 에이전트에 답하기

**Phone page**를 켜면 휴대폰에서 에이전트를 읽고, 허용하거나 답하고, 메시지를 보낼 수 있습니다.

- Tailscale을 거치므로 당신의 기기만 접속할 수 있습니다.
- 에이전트가 당신을 필요로 할 때 알림을 받을 수 있습니다.
- 기본값은 꺼짐이며, Flockbook 설정에서 켭니다.

## 빠른 시작

**에이전트에게 맡기기**(권장). Herdr app에서 아무 에이전트(Claude Code, Codex 등)에게 다음 문장을 주세요.

```text
Read ~/.config/herdr-app/AGENTS.md, then add this layout: https://github.com/minchenlee/flockbook/tree/main/herdr-app
```

에이전트는 공유 레이아웃에 대한 Herdr의 공식 절차를 따릅니다. [`herdr-app/RECIPE.md`](herdr-app/RECIPE.md)를 읽고, mod가 무엇을 실행하는지 알려 준 다음, 레이아웃과 mod, 헬퍼를 설치합니다.

**또는 한 줄로**(macOS 또는 Linux):

```sh
curl -fsSL https://github.com/minchenlee/flockbook/releases/latest/download/install.sh | sh
```

그다음 Herdr app에서 `layout.switch {"name": "flockbook"}`를 실행하세요. `ctrl-shift-l`을 누르면 원래 레이아웃으로 돌아갑니다. 무엇을 하는지 먼저 보려면 `sh` 뒤에 `-s -- --dry-run`을 붙이세요. 아무것도 쓰지 않습니다.

설치 프로그램은 기존 파일을 덮어쓰지 않습니다. 자신이 넣지 않은 flockbook이라는 이름의 레이아웃, mod, 테마가 있으면 아무것도 쓰지 않고 멈춥니다.

## 단축키

| 키 | 동작 |
| --- | --- |
| `⌘B` | 사이드바 보이기·숨기기 |
| `⌘K` | 명령 팔레트 |
| `⌘⇧I` | Needs you |
| `⌘J` | 나를 기다리는 다음 에이전트로 이동 |
| `⌘.` | 에이전트의 턴 중지 |
| `⌘⇧\` | Overview |
| `⌘⇧H` | History(History 설정이 켜져 있을 때) |
| `⌘⇧R` | Resources |
| `⌘F` / `⌘G` / `⌘⇧G` | 대화에서 찾기, 다음, 이전 |
| `` ⌃` `` | 에이전트의 터미널 |
| `⌘1` … `⌘9` | 탭으로 이동 |
| `⌘⇧,` | Flockbook 설정 |

설치 프로그램은 아직 쓰지 않는 키만 추가합니다.

## 제거

```sh
~/.config/herdr-app/flockbook/bin/flockbook-modfeed uninstall --dry-run   # 무엇을 지우는지 확인
~/.config/herdr-app/flockbook/bin/flockbook-modfeed uninstall
```

설치가 쓴 것을 제거하고, 그 뒤에 바꾼 파일은 남겨 둡니다. 모든 단계는 [herdr-app/README.md](herdr-app/README.md#uninstall)에 있습니다.

## Flockbook for Mac

네이티브 macOS 앱(macOS 15 이상)입니다. Herdr app 밖에서 같은 읽기 화면을 제공하며, Tailscale을 통한 휴대폰 원격 접속, 휴대폰 알림, 대기 메시지, 내장 터미널도 있습니다.

**[macOS용 다운로드](https://github.com/minchenlee/flockbook/releases/tag/v0.16.0)** · [웹사이트](https://flockbook.mclee.dev) · [기능 설명](docs/mac-app.md)

## 개인정보

Flockbook은 당신의 컴퓨터에서 실행되며 로컬 에이전트 세션 로그를 읽습니다. 원격 측정은 없습니다. 네트워크에는 업데이트 확인(끌 수 있음)과, 원격 접속이나 알림을 켰을 때만 접속합니다. 자세한 내용은 [영어 README의 Privacy](README.md#privacy)를 보세요.

**Summaries**(요약)는 기본값이 꺼짐입니다. 켜면 이 컴퓨터의 에이전트가 한 턴을 마칠 때마다 헬퍼가 코딩 에이전트 프로그램(Claude Code, Codex 또는 pi)을 한 번 실행해 당신의 마지막 메시지와 에이전트 답변의 끝부분을 넘깁니다. 그 프로그램은 당신의 계정으로 이를 모델 제공자에게 보냅니다.

## 라이선스

MIT. [LICENSE](LICENSE)와 [THIRD_PARTY_NOTICES.md](THIRD_PARTY_NOTICES.md)를 보세요.
