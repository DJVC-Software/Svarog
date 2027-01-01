# Étalonnage, le paquet des couleurs

Les réglages de couleur des gros logiciels de montage, en effets de clip
(SV-540) : roues lift, gamma, gain, température et teinte, courbes,
vibrance, et trois looks prêts. Comme [`retro`](../retro), il n'a ni code
ni commande : son manifeste décrit chaque effet en données, une chaîne de
filtres ffmpeg de la liste blanche, que la carte « Effets d'extension »
de l'inspecteur règle.

Le guide est `docs/extensions/effets.md`.

## Brancher

1. Installez-le depuis le catalogue (Réglages › Extensions), ou copiez ce
   dossier dans le dossier `extensions/` des données de Svarog.
2. Réglages › Extensions : cochez « Étalonnage ».
3. Ouvrez un projet, choisissez un clip : « Ajouter un effet » propose les
   sept effets.

## Ce qu'il apporte

| Effet | Paramètres | Filtres |
|---|---|---|
| Roues de couleur | teinte (0 à 359°) et force (0 à 100 %) des ombres, des tons moyens et des hautes lumières | `lutrgb` |
| Température et teinte | température (2 000 à 12 000 K, plus bas plus chaud), teinte vert-magenta (−100 à 100 %) | `colortemperature`, `colorchannelmixer` |
| Courbes | contraste en S (−100 à 100 %), noirs relevés, blancs tassés (0 à 100 %) | `lutyuv` |
| Vibrance | force (−100 à 100 %) | `vibrance` |
| Look Teal & orange | force | `lutrgb`, `vibrance` |
| Look Film chaud | force | `colortemperature`, `lutyuv`, `eq` |
| Look Nuit froide | force | `colortemperature`, `eq` |

Une roue suit la formule lift, gamma, gain de chaque canal :
`gain × (x + lift × (1 − x))`, à la puissance `1 / gamma`. Sa teinte se
répartit sur les trois canaux par `cos(h)`, `cos(h − 120°)` et
`cos(h − 240°)` : 30° tire vers l'orangé, 200° vers le bleu-vert. À force
nulle, elle ne change rien.

Les courbes ne passent pas par `curves`, que la liste blanche refuse
(`psfile` lit un fichier, `plot` en écrit un) : elles sont une formule de
`lutyuv` sur la luminance.

Un look est un effet à part, réglé par sa seule force : un manifeste ne
sait pas remplir les réglages d'un autre effet. La comparaison
avant/après viendra du cœur (SV-542).

Un agent les pose par `timeline_edit` :

```json
{"op": "set_clip", "clip_id": "7", "extension_effects": [
  {"extension": "etalonnage", "effect": "wheels", "values": {"gain": 40, "gain_hue": 30, "lift": 30, "lift_hue": 200}},
  {"extension": "etalonnage", "effect": "curves", "values": {"contrast": 25}}
]}
```
