# Flockbook

[English](README.md) · [繁體中文](README.zh-TW.md) · [简体中文](README.zh-CN.md) · [日本語](README.ja.md) · [한국어](README.ko.md) · [Français](README.fr.md) · [Deutsch](README.de.md) · **Español** · [Русский](README.ru.md)

> **No oficial.** Flockbook no está afiliado a Herdr, Inc., ni cuenta con su respaldo o soporte. Solo usa las API públicas de Herdr.

Las terminales de los agentes están llenas de ruido. Flockbook quita ese ruido: lees tus agentes de [Herdr](https://herdr.dev) con facilidad y encuentras rápido lo que tocaron. Mira en un solo lugar qué hizo cada agente, cuál te espera, y responde ahí mismo.

Viene en dos formas: un **layout y un mod para la app de Herdr** (macOS y Linux), donde llegan las novedades, y una **app nativa para macOS**.

**Hecho con IA.** Agentes de programación con IA escriben Flockbook: Claude Code escribe el código y un revisor de IA aparte (Codex o Claude) comprueba cada cambio. Una persona marca el rumbo, prueba la app y revisa cada cambio.

Esta es una traducción resumida. Los detalles de instalación, privacidad y cómo contribuir están en el [README en inglés](README.md).

<picture>
  <source media="(prefers-color-scheme: light)" srcset="herdr-app/preview-chat-light.png">
  <img src="herdr-app/preview-chat.png" alt="Flockbook en la app de Herdr: la barra lateral, una conversación con fichas de herramientas y el cuadro de respuesta" width="800">
</picture>

## Lo más destacado

### Lee cada agente como una conversación y respóndele ahí

Cada pestaña de Herdr con un agente se muestra como un chat, no como una terminal ruidosa.

- Las respuestas son Markdown con bloques de código y tablas. Las llamadas a herramientas se pliegan en fichas cortas, así ves lo que el agente dijo e hizo, no cada línea que imprimió.
- Una petición de permiso o una pregunta aparece como una tarjeta sobre el cuadro de respuesta. Respóndela con un clic o una tecla numérica, sin abrir la terminal.
- Al volver tras 5 minutos o más, una tarjeta **Since you left** dice cuánto tiempo estuviste fuera, cuántos mensajes llegaron y qué muestra el registro.
- **Needs you** lista todos los agentes que te esperan, en todos tus espacios.
- Funciona con Claude Code, Codex, Grok Build, Cursor, pi, oh-my-pi y Antigravity CLI.

### Responde a tus agentes desde el móvil

Activa la **Phone page** para leer tus agentes en el móvil, permitirles o contestarles, y escribirles.

- Va por Tailscale, así que solo tus propios dispositivos llegan a ella.
- Puede avisarte cuando un agente te necesita.
- Desactivada por defecto; actívala en los ajustes de Flockbook.

## Inicio rápido

**Pídeselo a un agente** (recomendado). En la app de Herdr, dale esto a cualquier agente (Claude Code, Codex, …):

```text
Read ~/.config/herdr-app/AGENTS.md, then add this layout: https://github.com/minchenlee/flockbook/tree/main/herdr-app
```

El agente sigue los pasos oficiales de Herdr para layouts compartidos. Lee [`herdr-app/RECIPE.md`](herdr-app/RECIPE.md), te dice qué ejecuta el mod e instala el layout, el mod y su helper.

**O en una línea** (macOS o Linux):

```sh
curl -fsSL https://github.com/minchenlee/flockbook/releases/latest/download/install.sh | sh
```

Después, en la app de Herdr, ejecuta `layout.switch {"name": "flockbook"}`. `ctrl-shift-l` vuelve a tu propio layout. Para ver antes qué hará, añade `-s -- --dry-run` después de `sh`; no se escribe nada.

La instalación nunca sobrescribe lo que tienes: si ya hay un layout, un mod o un tema llamado flockbook que ella no puso, se detiene y no escribe nada.

## Atajos

| Tecla | Acción |
| --- | --- |
| `⌘B` | Mostrar u ocultar la barra lateral |
| `⌘K` | Paleta de comandos |
| `⌘⇧I` | Needs you |
| `⌘J` | Ir al siguiente agente que te espera |
| `⌘.` | Detener el turno del agente |
| `⌘⇧\` | Overview |
| `⌘⇧H` | History (con el ajuste History activado) |
| `⌘⇧R` | Resources |
| `⌘F` / `⌘G` / `⌘⇧G` | Buscar en el chat, siguiente, anterior |
| `` ⌃` `` | La terminal del agente |
| `⌘1` … `⌘9` | Ir a una pestaña |
| `⌘⇧,` | Ajustes de Flockbook |

La instalación solo añade una tecla si todavía no la usas.

## Desinstalar

```sh
~/.config/herdr-app/flockbook/bin/flockbook-modfeed uninstall --dry-run   # ver qué se quitará
~/.config/herdr-app/flockbook/bin/flockbook-modfeed uninstall
```

Quita lo que escribió la instalación y conserva los archivos que cambiaste desde entonces. Todos los pasos están en [herdr-app/README.md](herdr-app/README.md#uninstall).

## Flockbook para Mac

Una app nativa de macOS (macOS 15 o posterior) con la misma vista de lectura, fuera de la app de Herdr. También tiene acceso remoto desde el móvil por Tailscale, notificaciones, mensajes en cola y una terminal integrada.

**[Descargar para macOS](https://github.com/minchenlee/flockbook/releases/tag/v0.16.0)** · [Sitio web](https://flockbook.mclee.dev) · [Funciones](docs/mac-app.md)

## Privacidad

Flockbook funciona en tu ordenador y lee los registros de sesión locales de los agentes. No tiene telemetría. Solo sale a la red para buscar actualizaciones (se puede desactivar) y cuando activas el acceso remoto o las notificaciones. Los detalles están en la sección [Privacy del README en inglés](README.md#privacy).

Los **Summaries** (resúmenes) están desactivados por defecto. Si los activas, el helper ejecuta una vez el programa de un agente de programación (Claude Code, Codex o pi) por cada turno terminado de un agente de este equipo. Le pasa tu último mensaje y el final de la respuesta del agente, y ese programa los envía a su proveedor de modelos con tu cuenta.

## Licencia

MIT. Consulta [LICENSE](LICENSE) y [THIRD_PARTY_NOTICES.md](THIRD_PARTY_NOTICES.md).
