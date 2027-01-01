# Voix nette, le paquet du son

Réduction de bruit et voix nette sur une piste audio (SV-541) : ce que
Premiere, Resolve et CapCut livrent d'office, apporté comme un paquet du
catalogue. Quatre effets audio, sans une ligne de code : le manifeste
décrit chacun en données, une chaîne de filtres ffmpeg dont l'inspecteur
règle les options.

Le cœur de Svarog a déjà, dans la carte « Effets audio » d'un clip, une
réduction de bruit `afftdn`, la « voix claire », un égaliseur et un
compresseur. Ce paquet apporte ce qu'ils ne font pas.

Le guide des effets est `docs/extensions/effets.md`.

## Brancher

1. Installez « Voix nette » depuis le catalogue (Extensions › Catalogue,
   rayon Son), ou copiez ce dossier dans le dossier `extensions/` des
   données de Svarog.
2. Réglages › Extensions : cochez « Voix nette ».
3. Ouvrez un projet, choisissez un clip : la carte « Effets d'extension »
   de l'inspecteur propose les quatre effets.

## Ce qu'il apporte

| Effet | Paramètres | Filtres |
|---|---|---|
| Débruitage neuronal | Modèle (Parole, pièce calme ; Voix, rires et toux ; Lieu bruyant), Force (0 à 100 %) | `arnndn` (RNNoise) |
| Voix radio | Dosage (0 à 100 %), Passe-haut (40 à 200 Hz), Dé-essage (0 à 100 %) | `highpass`, `equalizer` (présence à 3,5 kHz), `deesser`, `acompressor`, `dynaudnorm` |
| Souffle | Force (0 à 100 %), Portée (courte, large) | `anlmdn` |
| Bourdonnement | Secteur (50 Hz, 60 Hz), Force (0 à 100 %) | `bandreject` sur le fondamental et deux harmoniques |

Le débruitage neuronal passe en premier dans la liste d'un clip : la
voix radio relève ce qu'on lui donne, bruit compris.

Un agent les pose par `timeline_edit` :

```json
{"op": "set_clip", "clip_id": "7", "extension_effects": [
  {"extension": "voix-nette", "effect": "debruitage", "values": {"model": "parole"}},
  {"extension": "voix-nette", "effect": "radio", "values": {"dose": 60}}
]}
```

## Les modèles de RNNoise

`arnndn` lit un modèle, un fichier `.rnnn`. Les trois du dossier
`modeles/` viennent du dépôt
[`GregorR/rnnoise-models`](https://github.com/GregorR/rnnoise-models),
commit `3eee541a283fd3b8f81b85b1748e3b9ccbefa04d` (2 septembre 2018),
copiés à l'octet près :

| Fichier | Modèle d'origine | Pour | SHA-256 |
|---|---|---|---|
| `sh.rnnn` | somnolent-hogwash-2018-09-01 | la parole, dans une pièce ordinaire | `70bb6685eb0c2a1d18e2918dca3fbfbd39317010b1802eb1b6ea73a92f3fdec0` |
| `bd.rnnn` | beguiling-drafter-2018-08-30 | la voix, rires et toux compris | `ae3f7411e1e6a884f839a4a145c394408398f09854dbc1216ee02faafc98a17b` |
| `lq.rnnn` | leavened-quisling-2018-08-31 | la voix, dans un lieu bruyant | `1957528b752799fddf06270bc5469af7cf54c3badc358544ae2abed730943ff9` |

**Leur licence.** Le dépôt d'origine n'a pas de fichier de licence. Son
README dit, mot pour mot :

> With the exception of the tools/ directory and this file, none of this
> work is creative and thus none of it is subject to copyright.

L'auteur déclare ainsi les modèles hors du droit d'auteur, sans
condition : ils se redistribuent librement, et ce paquet, sous
GPL-3.0-or-later comme Svarog, les embarque tels quels. Rien du dossier
`tools/` n'est copié.

Le manifeste nomme chaque modèle par un paramètre `file` : un chemin
relatif au paquet, que Svarog résout lui-même dans ce dossier. Un chemin
qui en sortirait, ou un modèle absent, refuse le manifeste.
