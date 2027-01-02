# Des transitions pour les coupes

Une extension peut apporter **des transitions** que l'on pose sur une
coupe (SV-552) : des diagonales, des volets en tranches, un balayage
radial… Elles se rangent sous le nom de leur paquet dans l'onglet
Transitions et dans la liste « Forme » de l'inspecteur, après les
vingt-trois formes de Svarog, et le rendu comme la lecture les montrent.

**Une transition est un nom, pas un programme.** Le manifeste nomme, pour
chaque transition, une forme que le filtre `xfade` de ffmpeg dessine
lui-même, prise dans une **liste blanche fermée**. Aucune expression
(`custom` est refusé), aucun autre filtre, aucune option : la durée et
l'instant sont ceux que Svarog calcule pour toutes les transitions, et le
son fait le même `acrossfade`. Une extension qui n'apporte que des
transitions n'a pas de `command` ; le serveur lit son manifeste au
démarrage sans rien lancer ([ADR 0019](../adr/0019-extensions.md)).

Le paquet complet est [`examples/extensions/transitions-plus`](../../examples/extensions/transitions-plus) :
les trente-cinq formes d'`xfade` que Svarog ne montre pas.

## 1. Le manifeste

```toml
name = "transitions-plus"
title = "Transitions+"
version = "0.1.0"
provides = ["transition"]       # ou ["tools", "transition"] avec une commande

[[transitions]]
id = "diagonale-haut-gauche"    # a-z, 0-9, _ et -, 40 caractères au plus
title = "Diagonale haut gauche" # le nom montré, 80 caractères au plus
xfade = "diagbr"                # une forme de la liste blanche
```

| Champ | Règle |
|---|---|
| `id` | de 1 à 40 caractères parmi `a-z`, `0-9`, `_` et `-` ; distinct dans le manifeste |
| `title` | non vide, 80 caractères au plus ; la vignette l'abrège avec « … », son survol le donne entier |
| `xfade` | un nom de la liste ci-dessous, tel quel ; tout autre refuse le manifeste entier |

Un manifeste porte de 1 à 64 transitions. Un champ inconnu (`expr`, par
exemple) le refuse aussi : Réglages montre la raison.

## 2. La liste blanche

Les cinquante-huit formes d'`xfade` hors `custom`, relevées identiques sur
ffmpeg 7.0.2 (le minimum que Svarog exige), 8.0.1 et 9.0.3
(`crates/render/src/effect_book/xfade.rs`) :

`fade`, `wipeleft`, `wiperight`, `wipeup`, `wipedown`, `slideleft`,
`slideright`, `slideup`, `slidedown`, `circlecrop`, `rectcrop`, `distance`,
`fadeblack`, `fadewhite`, `radial`, `smoothleft`, `smoothright`, `smoothup`,
`smoothdown`, `circleopen`, `circleclose`, `vertopen`, `vertclose`,
`horzopen`, `horzclose`, `dissolve`, `pixelize`, `diagtl`, `diagtr`,
`diagbl`, `diagbr`, `hlslice`, `hrslice`, `vuslice`, `vdslice`, `hblur`,
`fadegrays`, `wipetl`, `wipetr`, `wipebl`, `wipebr`, `squeezeh`, `squeezev`,
`zoomin`, `fadefast`, `fadeslow`, `hlwind`, `hrwind`, `vuwind`, `vdwind`,
`coverleft`, `coverright`, `coverup`, `coverdown`, `revealleft`,
`revealright`, `revealup`, `revealdown`.

**Le nom d'`xfade` dit le sens de la frontière, pas d'où arrive l'image.**
`diagbr` fait entrer le plan par le coin **haut-gauche**, `smoothleft` par
la droite, `hlslice` par la droite. Nommez la transition par ce que l'on
voit : les titres de Transitions+ ont été relevés sur l'image, à
mi-transition d'une mire rouge vers une mire bleue.

## 3. Dans le projet

Le projet ne garde qu'une référence, comme pour un effet d'extension :

```json
{"kind": {"extension": "transitions-plus", "transition": "diagonale-haut-gauche"},
 "duration": "1/2"}
```

Un agent la pose par `timeline_edit` ; `timeline_inspect` la rend sous la
même forme :

```json
{"op": "set_transition", "track": "V1", "at": "2/1", "duration": "1/2",
 "kind": {"extension": "transitions-plus", "transition": "diagonale-haut-gauche"}}
```

Une transition qu'aucune extension active n'apporte est refusée en
`unknown_transition_shape`, sauf si le projet la porte déjà : la fenêtre
peut ainsi changer la durée d'une transition dont le paquet manque.

## 4. Paquet désinstallé

Le projet s'ouvre, et la transition y reste. **Elle se rend en fondu
enchaîné** : la durée, l'emprise, les poignées et le mélange du son sont
ceux que le montage a posés, seule la forme de l'image change. Refuser le
rendu bloquerait l'export d'un projet entier pour une forme ; rendre une
coupe franche changerait le temps du montage. L'inspecteur la dit
« Manquante · transitions-plus » et « Paquet absent : rendue en fondu
enchaîné » ; le paquet réinstallé, elle reprend sa forme.

Le serveur lit les manifestes à son démarrage : une extension activée
ensuite compte au prochain projet que la fenêtre ouvre.
