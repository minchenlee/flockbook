# Flockbook

[English](README.md) · [繁體中文](README.zh-TW.md) · [简体中文](README.zh-CN.md) · [日本語](README.ja.md) · [한국어](README.ko.md) · **Français** · [Deutsch](README.de.md) · [Español](README.es.md) · [Русский](README.ru.md)

> **Non officiel.** Flockbook n'est ni affilié à Herdr, Inc., ni approuvé ou soutenu par elle. Il n'utilise que les API publiques de Herdr.

Les terminaux des agents débordent de bruit. Flockbook enlève ce bruit : vous lisez vos agents [Herdr](https://herdr.dev) sans effort et retrouvez vite ce qu'ils ont touché. Voyez ce que chaque agent a fait, lequel vous attend, et répondez au même endroit.

Il existe sous deux formes : une **mise en page (layout) et un mod pour l'app Herdr** (macOS et Linux), où arrivent les nouveautés, et une **app macOS native**.

**Fait avec l'IA.** Des agents de code IA écrivent Flockbook : Claude Code écrit le code, et un relecteur IA distinct (Codex ou Claude) vérifie chaque changement. Une personne fixe la direction, teste l'app et relit chaque changement.

Ceci est une traduction abrégée. Les détails d'installation, la confidentialité et la façon de contribuer sont dans le [README en anglais](README.md).

<picture>
  <source media="(prefers-color-scheme: light)" srcset="herdr-app/preview-chat-light.png">
  <img src="herdr-app/preview-chat.png" alt="Flockbook dans l'app Herdr : la barre latérale, une conversation avec des puces d'outils et la zone de réponse" width="800">
</picture>

## Points forts

### Lire chaque agent comme une conversation, et y répondre

Chaque onglet Herdr où tourne un agent s'affiche comme un chat, et non comme un terminal bruyant.

- Les réponses sont en Markdown, avec blocs de code et tableaux. Les appels d'outils se replient en courtes puces : vous voyez ce que l'agent a dit et fait, pas chaque ligne affichée.
- Une demande d'autorisation ou une question apparaît comme une carte au-dessus de la zone de réponse. Répondez d'un clic ou d'une touche numérique, sans ouvrir le terminal.
- De retour après 5 minutes ou plus, une carte **Since you left** indique combien de temps vous êtes parti, combien de messages sont arrivés et ce que montre le journal.
- **Needs you** liste tous les agents qui vous attendent, dans tous vos espaces.
- Fonctionne avec Claude Code, Codex, Grok Build, Cursor, pi, oh-my-pi et Antigravity CLI.

### Répondre à vos agents depuis votre téléphone

Activez la **Phone page** pour lire vos agents sur votre téléphone, les autoriser ou leur répondre, et leur écrire.

- Elle passe par Tailscale : seuls vos propres appareils y accèdent.
- Elle peut vous prévenir quand un agent a besoin de vous.
- Désactivée par défaut ; activez-la dans les réglages de Flockbook.

## Démarrage rapide

**Demandez à un agent** (recommandé). Dans l'app Herdr, donnez ceci à n'importe quel agent (Claude Code, Codex, …) :

```text
Read ~/.config/herdr-app/AGENTS.md, then add this layout: https://github.com/minchenlee/flockbook/tree/main/herdr-app
```

L'agent suit les étapes officielles de Herdr pour les layouts partagés. Il lit [`herdr-app/RECIPE.md`](herdr-app/RECIPE.md), vous dit ce que le mod exécute, puis installe le layout, le mod et son assistant (helper).

**Ou en une ligne** (macOS ou Linux) :

```sh
curl -fsSL https://github.com/minchenlee/flockbook/releases/latest/download/install.sh | sh
```

Ensuite, dans l'app Herdr, lancez `layout.switch {"name": "flockbook"}`. `ctrl-shift-l` revient à votre propre layout. Pour voir d'abord ce qui sera fait, ajoutez `-s -- --dry-run` après `sh` : rien n'est écrit.

L'installation n'écrase jamais ce que vous avez : si un layout, un mod ou un thème nommé flockbook existe et qu'elle ne l'a pas mis là, elle s'arrête sans rien écrire.

## Raccourcis

| Touche | Action |
| --- | --- |
| `⌘B` | Afficher ou masquer la barre latérale |
| `⌘K` | Palette de commandes |
| `⌘⇧I` | Needs you |
| `⌘J` | Aller à l'agent suivant qui vous attend |
| `⌘.` | Arrêter le tour de l'agent |
| `⌘⇧\` | Overview |
| `⌘⇧H` | History (avec le réglage History activé) |
| `⌘⇧R` | Resources |
| `⌘F` / `⌘G` / `⌘⇧G` | Chercher dans le chat, suivant, précédent |
| `` ⌃` `` | Le terminal de l'agent |
| `⌘1` … `⌘9` | Aller à un onglet |
| `⌘⇧,` | Réglages de Flockbook |

L'installation n'ajoute une touche que si vous ne l'utilisez pas déjà.

## Désinstaller

```sh
~/.config/herdr-app/flockbook/bin/flockbook-modfeed uninstall --dry-run   # voir ce qui sera supprimé
~/.config/herdr-app/flockbook/bin/flockbook-modfeed uninstall
```

Elle supprime ce que l'installation a écrit et garde les fichiers que vous avez modifiés depuis. Toutes les étapes sont dans [herdr-app/README.md](herdr-app/README.md#uninstall).

## Flockbook pour Mac

Une app macOS native (macOS 15 ou plus récent) avec la même vue de lecture, en dehors de l'app Herdr. Elle offre aussi l'accès à distance depuis votre téléphone via Tailscale, des notifications, des messages en file d'attente et un terminal intégré.

**[Télécharger pour macOS](https://github.com/minchenlee/flockbook/releases/tag/v0.16.0)** · [Site web](https://flockbook.mclee.dev) · [Fonctionnalités](docs/mac-app.md)

## Confidentialité

Flockbook tourne sur votre ordinateur et lit les journaux de session locaux des agents. Il n'a aucune télémétrie. Il ne va sur le réseau que pour vérifier les mises à jour (désactivable) et quand vous activez l'accès à distance ou les notifications. Les détails sont dans la section [Privacy du README en anglais](README.md#privacy).

Les **Summaries** (résumés) sont désactivés par défaut. Une fois activés, l'assistant lance le programme d'un agent de code (Claude Code, Codex ou pi) à chaque tour terminé d'un agent de cette machine. Il lui passe votre dernier message et la fin de la réponse de l'agent, que ce programme envoie à son fournisseur de modèle, sous votre compte.

## Licence

MIT. Voir [LICENSE](LICENSE) et [THIRD_PARTY_NOTICES.md](THIRD_PARTY_NOTICES.md).
