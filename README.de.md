# Flockbook

[English](README.md) · [繁體中文](README.zh-TW.md) · [简体中文](README.zh-CN.md) · [日本語](README.ja.md) · [한국어](README.ko.md) · [Français](README.fr.md) · **Deutsch** · [Español](README.es.md) · [Русский](README.ru.md)

> **Inoffiziell.** Flockbook steht in keiner Verbindung zu Herdr, Inc. und wird von ihr weder empfohlen noch unterstützt. Es nutzt nur die öffentlichen APIs von Herdr.

Agent-Terminals sind voller Rauschen. Flockbook nimmt das Rauschen weg: Du liest deine [Herdr](https://herdr.dev)-Agents mühelos und findest schnell, was sie angefasst haben. Sieh an einem Ort, was jeder Agent getan hat, welcher auf dich wartet, und antworte direkt.

Es gibt Flockbook in zwei Formen: als **Layout und Mod für die Herdr-App** (macOS und Linux), wo Neues zuerst landet, und als **native macOS-App**.

**Mit KI gebaut.** KI-Coding-Agents schreiben Flockbook: Claude Code schreibt den Code, und ein separater KI-Reviewer (Codex oder Claude) prüft jede Änderung. Ein Mensch gibt die Richtung vor, testet die App und prüft jede Änderung.

Dies ist eine gekürzte Übersetzung. Details zur Installation, zum Datenschutz und zum Mitmachen stehen im [englischen README](README.md).

<picture>
  <source media="(prefers-color-scheme: light)" srcset="herdr-app/preview-chat-light.png">
  <img src="herdr-app/preview-chat.png" alt="Flockbook in der Herdr-App: die Seitenleiste, ein Gespräch mit Tool-Chips und das Antwortfeld" width="800">
</picture>

## Highlights

### Jeden Agent als Gespräch lesen und dort antworten

Jeder Herdr-Tab, in dem ein Agent läuft, erscheint als Chat statt als lautes Terminal.

- Antworten sind Markdown mit Codeblöcken und Tabellen. Tool-Aufrufe klappen zu kurzen Chips zusammen, sodass du siehst, was der Agent gesagt und getan hat, nicht jede ausgegebene Zeile.
- Eine Berechtigungsanfrage oder eine Frage erscheint als Karte über dem Antwortfeld. Beantworte sie per Klick oder Zifferntaste, ohne das Terminal zu öffnen.
- Bist du nach 5 Minuten oder mehr zurück, zeigt eine **Since you left**-Karte, wie lange du weg warst, wie viele Nachrichten kamen und was das Log zeigt.
- **Needs you** listet jeden Agent, der auf dich wartet, über alle Spaces hinweg.
- Funktioniert mit Claude Code, Codex, Grok Build, Cursor, pi, oh-my-pi und Antigravity CLI.

### Deinen Agents vom Handy aus antworten

Schalte die **Phone page** ein, um deine Agents auf dem Handy zu lesen, sie zu erlauben oder ihnen zu antworten.

- Sie läuft über Tailscale, sodass nur deine eigenen Geräte sie erreichen.
- Sie kann dich benachrichtigen, wenn ein Agent dich braucht.
- Standardmäßig aus; schalte sie in den Flockbook-Einstellungen ein.

## Schnellstart

**Einen Agent fragen** (empfohlen). Gib in der Herdr-App einem beliebigen Agent (Claude Code, Codex, …) diesen Text:

```text
Read ~/.config/herdr-app/AGENTS.md, then add this layout: https://github.com/minchenlee/flockbook/tree/main/herdr-app
```

Der Agent folgt Herdrs eigenen Schritten für geteilte Layouts. Er liest [`herdr-app/RECIPE.md`](herdr-app/RECIPE.md), sagt dir, was der Mod ausführt, und installiert Layout, Mod und den Helper.

**Oder in einer Zeile** (macOS oder Linux):

```sh
curl -fsSL https://github.com/minchenlee/flockbook/releases/latest/download/install.sh | sh
```

Führe dann in der Herdr-App `layout.switch {"name": "flockbook"}` aus. `ctrl-shift-l` wechselt zurück zu deinem eigenen Layout. Um zuerst den Plan zu sehen, hänge `-s -- --dry-run` an `sh` an; dann wird nichts geschrieben.

Die Installation überschreibt nie, was du hast: Gibt es schon ein Layout, einen Mod oder ein Theme namens flockbook, das sie nicht selbst angelegt hat, hält sie an und schreibt nichts.

## Tasten

| Taste | Aktion |
| --- | --- |
| `⌘B` | Seitenleiste ein- oder ausblenden |
| `⌘K` | Befehlspalette |
| `⌘⇧I` | Needs you |
| `⌘J` | Zum nächsten Agent, der auf dich wartet |
| `⌘.` | Den laufenden Schritt des Agents stoppen |
| `⌘⇧\` | Overview |
| `⌘⇧H` | History (wenn die History-Einstellung an ist) |
| `⌘⇧R` | Resources |
| `⌘F` / `⌘G` / `⌘⇧G` | Im Chat suchen, nächster, vorheriger Treffer |
| `` ⌃` `` | Das Terminal des Agents |
| `⌘1` … `⌘9` | Zu einem Tab wechseln |
| `⌘⇧,` | Flockbook-Einstellungen |

Die Installation fügt eine Taste nur hinzu, wenn du sie noch nicht verwendest.

## Deinstallieren

```sh
~/.config/herdr-app/flockbook/bin/flockbook-modfeed uninstall --dry-run   # sehen, was entfernt wird
~/.config/herdr-app/flockbook/bin/flockbook-modfeed uninstall
```

Sie entfernt, was die Installation geschrieben hat, und behält Dateien, die du seitdem geändert hast. Alle Schritte stehen in [herdr-app/README.md](herdr-app/README.md#uninstall).

## Flockbook für Mac

Eine native macOS-App (macOS 15 oder neuer) mit derselben Leseansicht außerhalb der Herdr-App. Dazu kommen Fernzugriff vom Handy über Tailscale, Benachrichtigungen, Nachrichten in der Warteschlange und ein eingebautes Terminal.

**[Für macOS herunterladen](https://github.com/minchenlee/flockbook/releases/tag/v0.16.0)** · [Website](https://flockbook.mclee.dev) · [Funktionen](docs/mac-app.md)

## Datenschutz

Flockbook läuft auf deinem Rechner und liest die lokalen Session-Logs der Agents. Es hat keine Telemetrie. Ins Netz geht es nur für die Update-Prüfung (abschaltbar) und wenn du Fernzugriff oder Benachrichtigungen einschaltest. Details im Abschnitt [Privacy des englischen README](README.md#privacy).

**Summaries** (Zusammenfassungen) sind standardmäßig aus. Eingeschaltet startet der Helper nach jeder abgeschlossenen Runde eines Agents auf diesem Rechner einmal das Programm eines Coding-Agents (Claude Code, Codex oder pi) und gibt ihm deine letzte Nachricht und das Ende der Antwort des Agents. Dieses Programm schickt den Text unter deinem Konto an seinen Modellanbieter.

## Lizenz

MIT. Siehe [LICENSE](LICENSE) und [THIRD_PARTY_NOTICES.md](THIRD_PARTY_NOTICES.md).
