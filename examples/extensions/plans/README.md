# Plans, l'exemple d'un onglet

L'exemple complet d'une extension qui ajoute un onglet fait de blocs au
panneau de gauche du montage (SV-498). L'onglet « Plans » montre la durée
de chaque plan vidéo du projet ouvert, en graphique et en tableau ; son
bouton pose un marqueur sur chaque plan de plus de 4 secondes, que Ctrl+Z
défait. L'épreuve du dépôt le lance contre le vrai serveur de Svarog
(`cmd/svarog-mcp/tests/review/plans.rs`).

Le guide est `docs/extensions/blocs.md`.

## Ce qu'il faut

- Python 3.11 ou plus récent ;
- le SDK MCP officiel, version 2 : `pip install --user "mcp>=2"`.

## Brancher

1. Copiez ce dossier dans le dossier `extensions/` des données de Svarog.
2. Réglages › Extensions : cochez « Plans ».
3. Ouvrez un projet : l'onglet « Plans » apparaît à côté d'Extensions.

## Comment il marche

| Outil | Quand la fenêtre l'appelle | Ce qu'il rend |
|---|---|---|
| `panel_render` | à l'ouverture de l'onglet, après chaque bouton, sur Actualiser | `{"blocks": [...]}` : un titre, un constat, un graphique, un tableau, un bouton |
| `mark_long` | sur le bouton « Marquer les plans de plus de 4,0 s » | une phrase, montrée sous les blocs |

Les deux reçoivent l'objet `svarog` (le serveur, son jeton, le projet) et
lisent la timeline par `timeline_inspect`, comme un agent.
