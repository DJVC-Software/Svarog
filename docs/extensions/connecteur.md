# Un connecteur de publication venu d'une extension

Une extension peut fournir à Diffusion un **connecteur de publication**
(SV-498), branché sur le port de SV-495 comme Buffer, Mastodon ou
`YouTube` : ses comptes s'ajoutent aux autres, ses posts se relèvent, et
Publier peut passer par elle. L'exemple complet est
[`examples/extensions/carnet`](../../examples/extensions/carnet), éprouvé
contre un faux service local par
`crates/review/src/extension/outlet/tests/carnet.rs`.

## 1. Le manifeste

```toml
name = "carnet"
title = "Carnet"
version = "0.1.0"
command = ["python3", "main.py"]
provides = ["connector"]          # ou ["tools", "connector"]

[connector]
name = "Carnet"                   # le nom montré dans Comptes et Connexions
glyph = "C"                       # une lettre, le logo
color = "#3a7bd5"                 # la teinte du logo
key_page = "https://carnet.example/reglages/jetons"
key_hint = "jeton@instance"       # l'invite du champ de la clé
can = ["accounts", "publish", "schedule", "post_figures"]

[connector.why]                   # ce que le connecteur ne sait pas, et pourquoi
delete = "l'API de Carnet ne supprime pas un post"
```

- `provides` absent vaut `["tools"]` : une extension d'avant SV-498 ne
  change pas. `"connector"` dans `provides` exige la section
  `[connector]`, et la section exige `"connector"` ; sinon le manifeste
  est refusé.
- `can` prend les noms : `accounts`, `publish`, `schedule`, `status`,
  `delete`, `post_figures`, `account_figures`. Un autre nom refuse le
  manifeste.
- Le connecteur s'appelle `ext-<name>` : jamais le nom d'un connecteur
  natif. Sa clé va au trousseau sous `connector:ext-<name>`.

## 2. Les outils

Chaque méthode du port est un outil MCP au nom fixé. Diffusion n'appelle
que ceux que `can` annonce ; un outil absent rend une erreur que
Diffusion montre telle quelle. **Chaque appel porte `key`**, la clé lue
au trousseau par la fenêtre à cet instant : l'extension ne la stocke
jamais, ni dans un fichier ni dans un journal.

| Outil | Arguments (en plus de `key`) | Réponse |
|---|---|---|
| `connector_roster` | — | `{"owner"?, "accounts": [{"id", "name", "network", "handle"?, "avatar"?, "disconnected"?}], "scopes"?: [..]}` |
| `connector_harvest` | `since` (secondes Unix), `scopes` | `{"posts": [{"account", "at", "id"?, "text"?, "link"?, "media"?, "figures"?: {"views", "reactions", "comments", "shares", "saves"}}]}` |
| `connector_queue` | `scopes` | `{"queue": [{"id", "channel", "status", "text"?, "link"?, "reason"?, "at"?}]}` |
| `connector_publish` | `account` `{id, name, network, handle}`, `text`, `kind` (`reel`, `story`, `post`, `carousel`, `text`), `when` (secondes Unix ou `null`), `ai`, `assets` `[{"media": "video" \| "image", "url"}]` | `{"id"}` |
| `connector_delete` | `id` | n'importe quoi |
| `connector_audience` | `account` | `{"followers"}` |

- La réponse se lit dans `structuredContent`, sinon dans le texte, qui
  doit alors être ce JSON.
- `id` d'un compte : préfixez-le du nom du service (`carnet:7`) pour
  qu'il ne croise pas un compte d'un autre connecteur. `scopes` est ce
  que `connector_roster` a rendu, repassé tel quel.
- Les fichiers d'un post sont déjà déposés sur le site de Svarog :
  l'extension reçoit leur adresse publique, jamais un chemin local.

## 3. Les erreurs

Une erreur est un résultat `isError: true` dont `structuredContent` porte
`fault` :

| `fault` | Ce que Diffusion dit |
|---|---|
| `key_refused` | clé refusée : la carte invite à la recoller |
| `throttled` | quota atteint |
| `unreachable` | injoignable, avec le texte |
| `down` | service en panne |
| autre ou absent | refusé, avec le texte |

## 4. Le processus

- **Il appartient à la fenêtre**, pas au projet : Diffusion le lance au
  premier appel, le garde pour les suivants, et il s'arrête avec la
  fenêtre. Une extension qui fournit aussi des outils a un second
  processus, celui du projet ; sa sortie d'erreur va dans
  `<nom>-connecteur.log`.
- **Recharger** (Réglages › Extensions) refait la liste des connecteurs
  sans relancer la fenêtre (SV-507) : celui d'une extension activée
  paraît dans Réglages › Comptes et Diffusion › Connexions, ses clés lues
  au trousseau sous `connector:ext-<name>` ; celui d'une extension
  désactivée disparaît des deux, son processus arrêté, ses clés gardées
  au trousseau pour son retour ; celui d'une extension restée active
  relance son processus au prochain appel, son code relu.
- Les bornes de l'ADR 0019 tiennent, sauf l'appel : **deux minutes**,
  pour qu'une extension figée ne retienne pas une relève. Une extension
  qui dépasse est arrêtée, l'appel se dit injoignable, et le suivant en
  relance une.
- **Le premier envoi se confirme** : Publier nomme l'extension et attend
  « Envoyer par l'extension », une fois par extension et par ouverture
  de la fenêtre.
