# Studio son, les effets audio créatifs

Réverbération, écho, chœur, voix de téléphone, voix grave ou aiguë
(SV-548) : ce que Premiere (« Essential Sound », Studio Reverb, Delay,
Pitch Shifter), Resolve (Fairlight FX) et CapCut (« Effets de voix »)
livrent d'office, apporté comme un paquet du catalogue pour que Svarog
reste léger. Neuf effets audio, sans une ligne de code : le manifeste
décrit chacun en données, une chaîne de filtres ffmpeg dont l'inspecteur
règle les options.

Le nettoyage de la voix (débruitage, souffle, bourdonnement) est dans
« Voix nette ». Le guide des effets est `docs/extensions/effets.md`.

## Brancher

1. Installez « Studio son » depuis le catalogue (Extensions › Catalogue,
   rayon Son), ou copiez ce dossier dans le dossier `extensions/` des
   données de Svarog.
2. Réglages › Extensions : cochez « Studio son ».
3. Ouvrez un projet, choisissez un clip : la carte « Effets d'extension »
   de l'inspecteur propose les neuf effets.

## Ce qu'il apporte

| Effet | Paramètres | Filtres |
|---|---|---|
| Réverbération | Lieu (petite pièce, salle, cathédrale), Mélange (25 à 100 %) | trois `aecho`, `volume` |
| Écho | Délai (125 à 750 ms), Répétitions (1 à 6), Niveau de l'écho (25 à 100 %) | `aecho`, `volume` |
| Chœur | Profondeur (0,5 à 4 ms), Mélange (20 à 90 %) | trois `chorus` d'une voix |
| Doublage | Retard (15 à 60 ms), Mélange (20 à 100 %) | `chorus` |
| Flanger | Vitesse (0,1 à 10 Hz), Profondeur (0 à 10 ms), Réinjection (−95 à 95 %), Mélange | `flanger` |
| Phaser | Vitesse (0,1 à 2 Hz), Réinjection, Retard (0,1 à 5 ms), Balayage (triangle, sinus) | `aphaser` |
| Voix d'appareil | Appareil (téléphone, radio lointaine, talkie-walkie), Dosage | deux `highpass`, deux `lowpass`, `acrusher` |
| Hauteur de voix | Hauteur (−12 à +12 demi-tons) | `asetrate`, `atempo` |
| Trémolo et vibrato | Vitesse (1 à 20 Hz), Trémolo, Vibrato (0 à 100 %) | `tremolo`, `vibrato` |

Un agent les pose par `timeline_edit` :

```json
{"op": "set_clip", "clip_id": "7", "extension_effects": [
  {"extension": "studio-son", "effect": "appareil", "values": {"device": "talkie"}},
  {"extension": "studio-son", "effect": "reverberation", "values": {"room": "cathedrale", "mix": 70}}
]}
```

## Comment c'est fait

**Les listes d'`aecho` et de `chorus`** (`delays`, `decays`…) sont du
texte que le filtre lit tel quel : un gabarit n'y calcule pas « deux fois
le délai ». Le délai de l'écho, ses répétitions et le lieu de la
réverbération sont donc des choix, dont chaque option écrit sa liste
entière. Chaque répétition de l'écho vaut 0,6 fois la précédente ; celles
qu'on n'a pas demandées sont à −100 dB. Le chœur enchaîne trois `chorus`
d'une voix, chacun à son retard et à sa vitesse.

**Les dosages passent par les gains**, qui sont des expressions : le son
direct entre moins fort dans `aecho` (`in_gain`), les réflexions gardent
leur niveau, et un `volume` final rend au son direct le sien. Le calcul
se fait en flottant (`volume` à `precision=float` en tête), pour que le
son direct baissé ne perde aucun bit.

**La voix d'appareil** tient en un choix : sa valeur (1, 2 ou 3) entre
dans les expressions `if(eq(…))` des fréquences de coupure et du grain
d'`acrusher`. Téléphone : 300 à 3 400 Hz ; radio lointaine : 500 à
2 500 Hz, un peu de grain ; talkie-walkie : 400 à 2 800 Hz, le grain
entier.

**La hauteur** : `asetrate` annonce le son à `48000 × 2^(n/12)` Hz, ce
qui le joue plus vite et plus haut (le son d'un clip arrive en 48 kHz aux
effets d'extension), puis `atempo` lui rend sa durée. Le timbre monte
avec la hauteur, comme une bande accélérée : `rubberband`, qui le
garderait, n'est pas dans toutes les constructions de ffmpeg.

**La queue s'arrête à la fin du clip.** Svarog rend au son, après ses
effets d'extension, la longueur de son clip : l'écho ou la réverbération
d'un clip ne déborde pas sur le suivant. Pour laisser sonner une queue,
allongez le clip sur un silence.
