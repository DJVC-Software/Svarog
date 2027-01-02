# Transitions+, le paquet de transitions

Trente-cinq transitions de plus pour les coupes (SV-552), celles que le
filtre `xfade` de ffmpeg dessine et que le cœur de Svarog ne montre pas.
Le paquet n'a ni code ni commande : son manifeste nomme, pour chaque
transition, une forme d'`xfade` prise dans la liste blanche de Svarog.

Le guide est `docs/extensions/transitions.md`.

## Brancher

1. Installez le paquet depuis Réglages › Extensions › Catalogue, ou
   copiez ce dossier dans le dossier `extensions/` des données de Svarog.
2. Cochez « Transitions+ ».
3. Ouvrez un projet : l'onglet Transitions les montre sous « Transitions+ »,
   après celles de Svarog ; glissez-en une sur une coupe.

## Ce qu'il apporte

Le sens se dit par le bord d'où le plan entrant arrive, comme pour les
transitions de Svarog ; il a été relevé sur l'image, à mi-transition
d'une mire rouge vers une mire bleue.

| Transition | Forme d'`xfade` | Ce que l'on voit |
|---|---|---|
| Diagonale haut gauche | `diagbr` | L'entrant gagne l'image depuis le coin haut-gauche, frontière en diagonale |
| Diagonale haut droite | `diagbl` | depuis le coin haut-droit |
| Diagonale bas gauche | `diagtr` | depuis le coin bas-gauche |
| Diagonale bas droite | `diagtl` | depuis le coin bas-droit |
| Angle haut gauche | `wipebr` | L'entrant gagne l'image depuis le coin haut-gauche, en rectangle |
| Angle haut droit | `wipebl` | depuis le coin haut-droit |
| Angle bas gauche | `wipetr` | depuis le coin bas-gauche |
| Angle bas droit | `wipetl` | depuis le coin bas-droit |
| Volet doux gauche | `smoothright` | Volet à la frontière fondue, l'entrant arrive par la gauche |
| Volet doux droit | `smoothleft` | par la droite |
| Volet doux haut | `smoothdown` | par le haut |
| Volet doux bas | `smoothup` | par le bas |
| Tranches gauche | `hrslice` | Volet en tranches décalées, l'entrant arrive par la gauche |
| Tranches droite | `hlslice` | par la droite |
| Tranches haut | `vdslice` | par le haut |
| Tranches bas | `vuslice` | par le bas |
| Vent gauche | `hrwind` | Volet à la frontière effilochée, l'entrant arrive par la gauche |
| Vent droit | `hlwind` | par la droite |
| Vent haut | `vdwind` | par le haut |
| Vent bas | `vuwind` | par le bas |
| Sortie gauche | `revealleft` | Le sortant glisse hors de l'image par la gauche et découvre l'entrant |
| Sortie droite | `revealright` | par la droite |
| Sortie haut | `revealup` | par le haut |
| Sortie bas | `revealdown` | par le bas |
| Rideau horizontal fermant | `horzclose` | L'entrant arrive par le haut et le bas, le sortant se resserre en bande horizontale |
| Rideau vertical fermant | `vertclose` | L'entrant arrive par les côtés, le sortant se resserre en bande verticale |
| Écrasement horizontal | `squeezeh` | Le sortant s'écrase en une ligne horizontale |
| Écrasement vertical | `squeezev` | Le sortant s'écrase en une ligne verticale |
| Balayage radial | `radial` | Une aiguille part de midi et balaie l'image dans le sens des aiguilles d'une montre |
| Cercle par le noir | `circlecrop` | Le sortant se resserre dans un cercle noir, l'entrant en sort |
| Rectangle par le noir | `rectcrop` | Le sortant se resserre dans un rectangle noir, l'entrant en sort |
| Fondu en gris | `fadegrays` | Le sortant passe en gris, puis l'entrant reprend ses couleurs |
| Fondu rapide | `fadefast` | Fondu enchaîné qui bascule vite vers l'entrant |
| Fondu lent | `fadeslow` | Fondu enchaîné qui garde longtemps le sortant |
| Fondu par distance | `distance` | L'entrant gagne d'abord là où les deux images diffèrent le plus |

Un agent en pose une par `timeline_edit` :

```json
{"op": "set_transition", "track": "V1", "at": "2/1", "duration": "1/2",
 "kind": {"extension": "transitions-plus", "transition": "diagonale-haut-gauche"}}
```

Désinstallé, le paquet laisse ses transitions au projet : elles se
rendent en fondu enchaîné, et reviennent avec lui.
