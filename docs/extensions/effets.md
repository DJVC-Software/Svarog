# Des effets vidéo et audio pour les clips

Une extension peut apporter **des effets** que l'on applique à un clip
(SV-510) : un grain, une vignette, un écho… Chaque effet se règle depuis
la carte « Effets d'extension » de l'inspecteur, et le rendu final comme la
lecture l'appliquent.

**Un effet est une donnée, pas un programme.** Le manifeste décrit une
chaîne de filtres ffmpeg, choisis dans une liste blanche, dont les options
sont remplies par des paramètres typés que Svarog écrit lui-même. Aucun code
de l'extension ne tourne pour un effet : une extension qui n'apporte que des
effets n'a pas de `command`, et Svarog ne lance rien pour elle. Le serveur
lit ces manifestes au démarrage sans exécuter quoi que ce soit, ce qui garde
vraie la règle de l'[ADR 0019](../adr/0019-extensions.md) : le serveur ne
lance jamais d'extension.

L'exemple complet est [`examples/extensions/retro`](../../examples/extensions/retro) :
un grain, une vignette, un voile coloré et un écho, sans une ligne de code.
[`examples/extensions/voix-nette`](../../examples/extensions/voix-nette)
apporte des effets de son, et les modèles de débruitage qu'ils lisent.

Le paquet [`examples/extensions/etalonnage`](../../examples/extensions/etalonnage)
(SV-540) va plus loin : roues lift, gamma, gain, courbes et looks, écrits
en expressions de `lutrgb` et `lutyuv`, qu'une option numérique de ffmpeg
évalue.

## 1. Le manifeste

```toml
name = "retro"
title = "Rétro"
version = "0.1.0"
provides = ["effect"]           # ou ["tools", "effect"] avec une commande

[[effects]]
id = "grain"                    # a-z, 0-9, _ et -, 40 caractères au plus
title = "Grain"                 # le nom montré, 80 caractères au plus
kind = "video"                  # "video" ou "audio"

[[effects.params]]
name = "amount"                 # le nom de l'emplacement {amount}
title = "Force"
type = "number"
min = 0
max = 100
default = 25
unit = "%"                      # facultatif, 12 caractères au plus

[[effects.filters]]
name = "noise"
options = { alls = "{amount}", allf = "t" }
```

| Champ | Limites |
|---|---|
| `[[effects]]` | de 1 à 32 par extension, identifiants distincts |
| `params` | 12 au plus par effet, noms distincts |
| `filters` | de 1 à 8 par effet, appliqués dans l'ordre |
| `options` | 16 au plus par filtre ; clé en `a-z`, `0-9`, `_`, 32 caractères au plus, sans `file` |

Une erreur dans un effet refuse le manifeste entier, sa raison montrée
dans Réglages › Extensions : un manifeste à moitié valide n'est jamais
chargé.

## 2. Les paramètres

| `type` | Champs | Ce que l'emplacement reçoit |
|---|---|---|
| `number` | `min`, `max`, `default` entiers ; `scale` facultatif, 1, 10, 100 ou 1000 | l'entier divisé par `scale` : `40` avec `scale = 100` écrit `0.40` |
| `switch` | `default` booléen ; `on` et `off`, les textes écrits | `on` allumé, `off` éteint |
| `color` | `default` en `#rrggbb` | `0xrrggbb` |
| `choice` | `default`, l'identifiant d'une option ; `options`, de 1 à 12 `{ id, title, value }` | la `value` de l'option choisie |
| `file` | `default`, l'identifiant d'une option ; `options`, de 1 à 12 `{ id, title, path }` | le chemin absolu du fichier choisi, dans le dossier de l'extension |

Le clip garde l'entier, le booléen, la couleur ou l'identifiant de l'option,
jamais le texte écrit : c'est Svarog qui l'écrit, au rendu, d'après le
manifeste. Une valeur absente ou qui ne va plus (un manifeste dont les
bornes ont changé) se rend à son défaut.

### Un fichier du paquet

Un paramètre `file` (SV-541) propose des fichiers que l'extension
apporte, un modèle de débruitage par exemple :

```toml
[[effects.params]]
name = "model"
title = "Modèle"
type = "file"
default = "parole"
options = [
  { id = "parole", title = "Parole", path = "modeles/sh.rnnn" },
  { id = "bruyant", title = "Lieu bruyant", path = "modeles/lq.rnnn" },
]
```

**Jamais un chemin libre.** `path` est relatif au dossier de l'extension,
fait de segments `a-z`, `0-9`, `.`, `_` et `-` séparés par `/`, aucun
commençant par un point : ni `..`, ni racine, ni lecteur. Svarog le
résout lui-même quand il lit le dossier de l'extension, et refuse le
manifeste entier si le fichier manque, n'est pas un fichier ordinaire,
ou si sa cible sort du dossier (par un lien symbolique par exemple). Le
clip ne garde que l'identifiant de l'option.

Un paramètre `file` ne remplit qu'une option : celle par laquelle un
filtre de la liste lit son fichier, **seule** dans son gabarit. Ce filtre
n'admet alors que ses options listées. Aujourd'hui, un seul : `arnndn`,
dont l'option `model` reçoit le fichier, et qui n'admet que `mix` en
plus ; son alias `m` est refusé. L'exemple est
[`examples/extensions/voix-nette`](../../examples/extensions/voix-nette).

## 3. Les filtres et leurs gabarits

**Les filtres admis** sont ceux qui transforment l'image ou le son reçu,
sans fichier ni réseau :

- image : `avgblur`, `boxblur`, `chromashift`, `colorbalance`,
  `colorchannelmixer`, `colorize`, `colortemperature`, `deband`, `drawbox`,
  `edgedetect`, `eq`, `exposure`, `gblur`, `gradfun`, `hflip`, `hue`,
  `lutrgb`, `lutyuv`, `negate`, `noise`, `rgbashift`, `unsharp`, `vflip`,
  `vibrance`, `vignette` ;
- son : `acompressor`, `acrusher`, `aecho`, `alimiter`, `anlmdn`,
  `aphaser`, `arnndn` (son modèle par un paramètre `file` seulement),
  `asetrate`, `atempo`, `bandpass`, `bandreject`, `bass`, `chorus`, `crystalizer`, `deesser`,
  `dynaudnorm`, `equalizer`, `extrastereo`, `flanger`, `highpass`,
  `lowpass`, `stereowiden`, `treble`, `tremolo`, `vibrato`, `volume`.

Un effet `video` n'emploie que des filtres d'image, un effet `audio` que des
filtres de son. Tout autre filtre est refusé, et notamment ceux qui ouvrent
un fichier ou une connexion (`movie`, `amovie`, `sendcmd`, `zmq`, `curves`
et son `psfile`…).

**Un effet de son reçoit du 48 kHz stéréo, et sa sortie garde la longueur
du clip** (SV-548) : après ses effets d'extension, Svarog remet le son en
48 kHz stéréo, le complète de silence et le coupe à la durée du clip. La
queue d'un `aecho` s'arrête donc à la fin du clip, et un changement de
hauteur s'écrit `asetrate` à `48000*k` puis `atempo` à `1/k`, la durée
rendue par le second.

**Les listes d'`aecho` et de `chorus`** (`delays`, `decays`, `speeds`,
`depths`) sont du texte que le filtre lit tel quel, pas des expressions :
`{delay}*2` n'y calcule rien. Une liste entière vient d'un choix, dont
chaque option écrit la sienne. Les gains, les fréquences et la plupart des
réglages numériques sont, eux, des expressions ffmpeg : `0.25/{mix}` ou
`if(eq({device},1),300,500)` s'y évaluent.

**Un gabarit** est le texte d'une option : des caractères fixes, et des
emplacements `{nom}` qui nomment un paramètre de l'effet. Les caractères
fixes admis sont les lettres, les chiffres et `. _ + - * / ( ) @ | ,` :
de quoi écrire `{amount}*PI/200` ou `{tint}@{strength}`, jamais un
séparateur de graphe (`;`, `[`, `]`), une option de plus (`:`, `=`), un
guillemet ni une barre oblique inverse. Un emplacement qui ne nomme aucun
paramètre refuse le manifeste.

Les valeurs, elles, ne sont jamais du texte libre : un entier, un des deux
textes d'une bascule, une couleur ou la `value` d'une option, chacun jugé
au chargement avec les mêmes caractères que le gabarit, puis échappé à
l'écriture du graphe comme toute option.

## 4. L'appliquer

1. Copiez le dossier dans le dossier `extensions/` des données de Svarog,
   puis cochez l'extension dans **Réglages › Extensions**.
2. Ouvrez un projet et choisissez un clip : la carte **Effets d'extension**
   de l'inspecteur propose, sous « Ajouter un effet », les effets des
   extensions actives. Un clip de piste son ne se voit offrir que des
   effets `audio`.
3. Chaque effet ajouté a sa case (l'allumer, l'éteindre), ses boutons ↑ et
   ↓ (l'ordre est celui du rendu), « Retirer », et un réglage par
   paramètre. Chaque geste est **un seul** `set_clip`, que Ctrl+Z défait.

Le serveur lit les effets des extensions actives **à son démarrage** ; la
fenêtre en lance un neuf à chaque projet qu'elle ouvre. Une extension
cochée ou modifiée compte donc au prochain projet ouvert ; Recharger met à
jour la carte, pas le serveur déjà lancé.

## 5. Un effet dont l'extension manque

Le projet garde l'effet par son nom — l'extension et l'effet — avec ses
valeurs. Si l'extension est absente, désactivée, ou ne l'apporte plus, le
projet s'ouvre quand même : la carte dit « Extension absente : ignoré au
rendu », le rendu l'ignore, et on peut encore le retirer ou le déplacer.
Réactivée, l'extension le rend de nouveau, tel quel.

## 6. Pour un agent

Pas d'outil de plus : `timeline_edit` porte les effets d'extension dans
`set_clip`, sous `extension_effects`, **la liste entière** dans son ordre
d'application. `[]` les retire tous.

```json
{"name": "timeline_edit", "arguments": {"op": "set_clip", "clip_id": "7",
 "extension_effects": [
   {"extension": "retro", "effect": "grain", "values": {"amount": 40, "texture": "heavy"}},
   {"extension": "retro", "effect": "echo", "enabled": false}
 ]}}
```

Le serveur juge chaque effet nouveau contre le manifeste de son extension
active : un effet inconnu, un paramètre inconnu ou une valeur hors bornes
sont refusés en `invalid_params`, `details.parameter = "extension_effects"`,
avec une phrase qui nomme l'effet et ce qui était attendu, par exemple
`extension_effects[0] : effet « grain » : paramètre « amount » : un entier
de 0 à 100`. Un effet déjà posé sur le clip et renvoyé tel quel n'est pas
rejugé : un agent peut réordonner la liste d'un clip dont une extension
manque. `timeline_inspect` rend `extension_effects` de chaque clip qui en a.
