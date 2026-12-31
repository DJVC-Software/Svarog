# Graphes, l'exemple des médias générés

L'exemple complet d'une extension qui fournit des **générateurs de
médias** (SV-512, ADR 0021). Trois générateurs dessinent, image par image,
des graphes animés sur fond transparent, à poser sur une vidéo :

| Générateur | Ce qu'il dessine | Réglages |
|---|---|---|
| `courbe` | une courbe qui se trace de gauche à droite, la valeur atteinte au bout | titre, unité, valeurs, couleurs, épaisseur, grille |
| `barres` | une barre par valeur, qui monte l'une après l'autre | titre, étiquettes, valeurs, couleurs, valeurs affichées |
| `enquete` | une carte de liens d'enquête : les personnes et les sociétés apparaissent, puis les flèches qui les relient | titre, nœuds, liens étiquetés, disposition, couleurs |

La durée de chacun se règle dans la recette (`duration`), comme ses
valeurs. Le contrat que l'extension suit est
`docs/extensions/generateurs.md`.

## Ce qu'il faut

- Python 3.9 ou plus récent ;
- **pycairo** : `pip install --user pycairo`, ou le paquet de votre
  système (`python3-cairo` sous Debian et Fedora). Sans lui, une
  génération échoue en le disant : « pycairo manque : l'installer avec… ».

Aucun SDK MCP : un générateur ne parle pas MCP, il lit une demande et
écrit des images.

## Brancher

1. Copiez ce dossier dans le dossier `extensions/` des données de Svarog
   (`~/.local/share/svarog/extensions/` sous Linux).
2. Réglages › Extensions : cochez « Graphes animés ».
3. Un agent pose une recette :

   ```json
   {"recipe": {"extension": "graphes", "generator": "barres",
               "values": {"title": "Budget", "values": "820, 410, 160"},
               "duration": "4"},
    "track": "Titres"}
   ```

   par `media_import` ; le clip est posé aussitôt, et le graphe se génère
   en arrière-plan dans `<projet>.svarog.d/generated/`.

## L'essayer sans Svarog

```sh
mkdir -p /tmp/graphes
echo '{"svarog_generator": 1, "generator": "barres", "values": {"title": "Essai",
  "labels": "A, B", "values": "3, 5", "color": "#3d8bfdff", "text_color": "#ffffffff",
  "background": "#202020ff", "show_values": true}, "output_dir": "/tmp/graphes",
  "frames": 30, "width": 640, "height": 360}' | python3 main.py
```

Chaque ligne de la sortie est une progression ; les images sont
`/tmp/graphes/00001.png` à `00030.png`. L'épreuve du dépôt fait générer
les trois pour de vrai (`crates/review/src/extension/generator/tests.rs`).
