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
| `command` | oui, sauf pour une extension qui n'apporte que des effets ou des transitions | de 1 à 32 arguments, chacun non vide, sans caractère nul, 200 caractères au plus | le programme, puis ses arguments |
| `provides` | non | non vide, parmi `tools`, `connector`, `panel`, `generator`, `effect` et `transition` ; absent, `["tools"]` ; `generator` ne se mêle ni à `tools`, ni à `connector`, ni à `panel` | ce que l'extension fournit : des outils au montage, un connecteur de publication, un onglet ou une carte, des générateurs de médias, des effets pour les clips, des transitions pour les coupes |
| `[connector]` | si `provides` dit `connector` | voir [`connecteur.md`](connecteur.md) | la fiche du connecteur : nom, logo, page des clés, capacités |
| `[panel]` | si `provides` dit `panel` | voir [`blocs.md`](blocs.md) | l'onglet ou la carte : titre, pastille, emplacement |
| `[[generator]]` | si `provides` dit `generator`, au moins une | voir [`generateurs.md`](generateurs.md) | chaque générateur : sortie, durée, cadence, taille, paramètres typés |
| `[[effects]]` | si `provides` dit `effect` | de 1 à 32, voir [`effets.md`](effets.md) | chaque effet : identifiant, titre, nature, paramètres, chaîne de filtres |
| `[[transitions]]` | si `provides` dit `transition` | de 1 à 64, voir [`transitions.md`](transitions.md) | chaque transition : identifiant, titre, forme d'`xfade` de la liste blanche |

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

## La provenance, `.svarog-origin.json`

Une extension installée par Réglages ou par `svarog-mcp extension install`
(SV-511) porte, à côté de son manifeste, un fichier `.svarog-origin.json`
que Svarog écrit : d'où elle vient, pour la mettre à jour et pour la montrer
avant de l'activer.

```json
{ "kind": "git", "source": "https://exemple.org/miniatures.git" }
```

`kind` vaut `folder`, `archive` ou `git`, et `source` le chemin absolu ou
l'adresse. Un paquet du catalogue (SV-529) porte `package`, et `source`
son nom, sa version et l'index d'où il vient :

```json
{ "kind": "package", "source": { "name": "retro", "version": "0.1.0", "index": "https://…/index.json" } }
```

`example` reste lu : c'est un exemple que Svarog embarquait avant SV-529,
qui se met à jour depuis le paquet du même nom. **Ce n'est pas un champ du
manifeste** : l'auteur n'a rien à écrire, et l'empreinte qui retient
l'activation ne porte que sur `extension.toml`. Un fichier de ce nom livré
par l'auteur est remplacé à l'installation. Sans lui, l'extension a été
posée à la main, et rien ne dit d'où la mettre à jour.
