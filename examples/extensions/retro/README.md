# Rétro, l'exemple d'effets

L'exemple complet d'une extension qui apporte des effets aux clips
(SV-510) : un grain, une vignette et un voile coloré sur l'image, un
écho sur le son. Elle n'a ni code ni commande : son manifeste décrit
chaque effet en données, une chaîne de filtres ffmpeg dont les options
sont remplies par les valeurs que l'inspecteur règle.

Le guide est `docs/extensions/effets.md`.

## Brancher

1. Copiez ce dossier dans le dossier `extensions/` des données de Svarog.
2. Réglages › Extensions : cochez « Rétro ».
3. Ouvrez un projet, choisissez un clip : la carte « Effets d'extension »
   de l'inspecteur propose les quatre effets.

## Ce qu'il apporte

| Effet | Nature | Paramètres | Filtre |
|---|---|---|---|
| Grain | image | Force (0 à 100 %), Texture (Fin, Appuyé) | `noise` |
| Vignette | image | Force (0 à 100 %), Bords éclaircis | `vignette` |
| Voile coloré | image | Teinte, Opacité (0 à 100 %) | `drawbox` plein cadre |
| Écho | son | Retard (50 à 1 000 ms), Retour (0 à 90 %) | `aecho` |

Un agent les pose par `timeline_edit` :

```json
{"op": "set_clip", "clip_id": "7", "extension_effects": [
  {"extension": "retro", "effect": "grain", "values": {"amount": 40, "texture": "heavy"}},
  {"extension": "retro", "effect": "veil", "values": {"tint": "#704214"}}
]}
```
