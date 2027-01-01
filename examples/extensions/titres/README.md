# Titres animés, un paquet du catalogue

Quatre **générateurs de titres** (SV-535) qui dessinent, image par image,
sur fond transparent, ce que les logiciels de montage livrent d'office. Le
titre se pose sur une piste au-dessus de la vidéo et se règle dans la
carte « Généré par Titres animés » de l'inspecteur.

| Générateur | Ce qu'il dessine | Réglages |
|---|---|---|
| `bandeau` | un bandeau bas : la barre glisse depuis le bord, le cartouche s'ouvre, le nom sort de la barre, la fonction paraît | nom, fonction, coin, taille, police, gras, couleurs de la barre, du cartouche et des textes |
| `ouverture` | un titre d'ouverture, lettre par lettre ou en zoom, un trait qui s'étire, un sous-titre | titre, sous-titre, apparition, position, taille, police, ombre, couleurs |
| `compteur` | un nombre qui monte jusqu'à sa cible en freinant, un saut à l'arrivée | départ, arrivée, décimales, séparateur des milliers, durée de la montée, préfixe, suffixe, légende, position, taille, police, couleurs |
| `abonne` | un appel à s'abonner : le bouton saute à l'écran, un curseur clique, le bouton passe à « Abonné », la cloche sonne | textes avant et après le clic, chaîne, position, taille, police, cloche, curseur, couleurs, instant du clic |

Chacun a une **entrée** et une **sortie** réglables en secondes. La
durée du média se règle comme pour tout générateur : un titre allongé
tient plus longtemps à l'écran, il n'entre pas plus lentement. La
**police** est un nom de famille installée (`Sans`, `Serif`, `Inter`…) ;
une famille absente prend la plus proche.

## Ce qu'il faut

- Python 3.9 ou plus récent ;
- **pycairo** : `pip install --user pycairo`, ou le paquet de votre
  système (`python3-cairo` sous Debian et Fedora). Sans lui, une
  génération échoue en le disant : « pycairo manque : l'installer avec… ».

C'est la bibliothèque de l'exemple `graphes` : un poste qui a l'un a
l'autre.

## Brancher

Réglages › Extensions › Catalogue, rayon « Titres » : Installer, puis
cocher « Titres animés ». Hors ligne, copiez ce dossier dans le dossier
`extensions/` des données de Svarog (`~/.local/share/svarog/extensions/`
sous Linux). Un agent pose une recette par `media_import` :

```json
{"recipe": {"extension": "titres", "generator": "bandeau",
            "values": {"name": "Camille Laurent", "role": "Maire"},
            "duration": "5"},
 "track": "Titres"}
```

## L'essayer sans Svarog

```sh
mkdir -p /tmp/titres
echo '{"svarog_generator": 1, "generator": "compteur", "values": {"end": 1200,
  "suffix": " vues"}, "output_dir": "/tmp/titres", "duration": "3/1",
  "frame_rate": "30/1", "frames": 90, "width": 1280, "height": 720}' | python3 main.py
```

Une valeur absente prend le défaut du dessin. Les images sont
`/tmp/titres/00001.png` à `00090.png`. L'épreuve du dépôt fait générer les
quatre pour de vrai (`crates/review/src/extension/generator/tests/titles.rs`).
