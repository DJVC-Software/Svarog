# Le manifeste, `extension.toml`

Chaque extension a un `extension.toml` à la racine de son dossier. La fenêtre
le lit borné (64 Kio au plus, en UTF-8), le juge, et le montre refusé avec sa
raison s'il enfreint une règle ; rien n'est lancé tant qu'il n'est pas valide
(`crates/review/src/extension/manifest.rs`).

```toml
name = "miniatures"                  # = nom du dossier
title = "Miniatures YouTube"
version = "0.1.0"
description = "Tire trois miniatures du clip choisi."
command = ["python3", "main.py"]
```

| Champ | Exigé | Règle | Ce qu'il fait |
|---|---|---|---|
| `name` | oui | `a-z`, `0-9` et `-`, de 1 à 40 caractères, **égal au nom du dossier** | reconnaît l'extension : son activation, son journal `<nom>.log` |
| `title` | oui | non vide, 200 caractères au plus | le nom montré dans Réglages et l'onglet Extensions |
| `version` | oui | non vide, 200 caractères au plus | montrée après le titre, telle que l'auteur l'écrit |
| `description` | non | 1 000 caractères au plus | la phrase sous le titre dans Réglages |
| `command` | oui | de 1 à 32 arguments, chacun non vide, sans caractère nul, 200 caractères au plus | le programme, puis ses arguments |
| `provides` | non | non vide, parmi `tools`, `connector` et `panel` ; absent, `["tools"]` | ce que l'extension fournit : des outils au montage, un connecteur de publication, un onglet ou une carte |
| `[connector]` | si `provides` dit `connector` | voir [`connecteur.md`](connecteur.md) | la fiche du connecteur : nom, logo, page des clés, capacités |
| `[panel]` | si `provides` dit `panel` | voir [`blocs.md`](blocs.md) | l'onglet ou la carte : titre, pastille, emplacement |

## La commande

Elle est lancée **sans shell**, depuis le dossier de l'extension : pas de `|`,
de `&&`, de `$VAR` ni de `~`. Réglages la montre un argument par bloc, telle
qu'elle sera lancée.

- Un premier argument avec un `/` est un chemin du dossier de l'extension :
  `["./target/release/miniatures"]`.
- Sans `/`, il est cherché dans le `PATH` : `["python3", "main.py"]`,
  `["node", "main.mjs"]`.

L'extension reçoit l'environnement de la fenêtre, moins `SVAROG_MCP_TOKEN` :
son jeton lui arrive à chaque appel, dans l'objet `svarog`
([`outils.md`](outils.md)).

## L'empreinte

L'activation dans Réglages retient l'empreinte SHA-256 des octets du
manifeste. Un manifeste modifié, d'un caractère, redevient inactif, et
Réglages le dit : « Manifeste modifié depuis son activation ». Le code de
l'extension, lui, peut changer sans la désactiver : **Recharger** la relance
avec son nouveau code.
