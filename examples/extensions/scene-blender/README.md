# Scène Blender, l'exemple Blender des médias générés

Une extension qui fournit un **générateur de médias** (SV-514, ADR 0021,
point 4) : une scène 3D rendue par Blender sans fenêtre, image par image,
et réglable depuis Svarog comme n'importe quelle recette.

La scène vient, au choix :

- d'un **fichier `.blend`** choisi dans le paramètre « Fichier de scène » ;
- d'un **script Python de scène** (`.py`) choisi au même endroit : il est
  exécuté dans Blender, dans une scène vide, et construit ce qu'il veut ;
- sans fichier, de la **scène de démonstration**, construite par
  `demo.py` : le titre « SVAROG » en 3D, debout sur un sol, une lumière de
  studio, une caméra qui en fait le tour. Aucun `.blend` n'est livré.

## Les réglages

| Groupe | Réglages | Ce qu'ils touchent |
|---|---|---|
| Scène | fichier, images de début et de fin | la scène, et l'intervalle de son animation rendu : 0 en fin rend une image de la scène par image du média ; une fin donnée étire l'intervalle sur la durée du média |
| Texte | texte, objet texte | le corps de l'objet texte nommé, ou du premier par nom ; un texte vide garde celui du fichier |
| Caméra | garder celle du fichier, position, cible, focale, tour | la caméra de la scène, placée en `position`, tournée vers `cible`, qui parcourt `tour` degrés autour de la cible sur la durée du média |
| Lumière | garder celle du fichier, lumière, couleur, intensité | la lumière nommée, ou la première par nom |
| Rendu | moteur, échantillons, fond transparent | Eevee ou Cycles, le nombre d'échantillons, le ciel transparent |

Les nombres sont ceux du manifeste : bornés, au pas qu'il dit (0,1 m pour
une position, 1 mm pour la focale). La taille, la cadence et la durée sont
celles de la recette.

## Ce qu'il faut

- Python 3.9 ou plus récent, pour le lanceur `main.py` ;
- **Blender** 4.2 ou plus récent (éprouvé avec 5.3). Il est cherché :
  1. dans la variable d'environnement `SVAROG_BLENDER`, si elle est posée :
     le chemin de son programme ;
  2. dans le `PATH` (`blender`) ;
  3. là où l'installateur officiel le pose sous macOS et Windows.

  Introuvable, une génération échoue en le disant : « Blender introuvable :
  l'installer depuis https://www.blender.org/download/ ou donner le chemin
  de son programme dans la variable SVAROG_BLENDER ».

## Comment il rend

`main.py` lit la demande, trouve Blender et le lance avec un tableau
d'arguments, sans shell :

```
blender -b --factory-startup -Y --python-exit-code 1 [scène.blend] --python scene.py -- '<réglages en JSON>'
```

- `--factory-startup` ignore vos préférences et vos modules : une recette
  rend pareil sur chaque poste.
- `-Y` refuse les scripts embarqués dans un `.blend` ; seuls `scene.py` et
  le script de scène que vous avez choisi s'exécutent. Un pilote d'animation
  écrit en Python complet ne s'évalue donc pas.
- Cycles essaie la carte graphique (OptiX, CUDA, HIP, Metal, oneAPI). Un
  Blender qui la voit sans savoir rendre dessus — celui d'une
  distribution, sans noyaux CUDA compilés — repasse au processeur, et le
  journal le dit.
- La progression vient de la sortie de Blender : chaque « Saved: '…' » d'une
  image enregistrée devient une ligne `{"progress": …}`.
- **Annuler arrête Blender.** Svarog arrête une génération en tuant
  `main.py` ; sous Linux, le noyau tue Blender avec lui, et ailleurs
  `scene.py` s'arrête avant l'image suivante quand son lanceur n'est plus
  là.

Un script de scène est du code : il s'exécute avec vos droits. Ne
choisissez que des scripts que vous avez écrits ou relus. La clé du cache
hache le contenu du fichier choisi, pas les textures ou les bibliothèques
qu'un `.blend` lie : changez la recette, ou la version, pour regénérer
après les avoir changées.

## Brancher

1. Réglages › Extensions › Exemples : installez « Scène Blender », ou
   copiez ce dossier dans le dossier `extensions/` des données de Svarog.
2. Cochez-la.
3. Un agent pose une recette par `media_import` :

   ```json
   {"recipe": {"extension": "scene-blender", "generator": "scene",
               "values": {"text": "Épisode 3", "orbit": 90}, "duration": "3"},
    "track": "Titres"}
   ```

## L'essayer sans Svarog

```sh
mkdir -p /tmp/scene
echo '{"svarog_generator": 1, "generator": "scene", "output_dir": "/tmp/scene",
  "frame_rate": "30/1", "frames": 30, "width": 640, "height": 360,
  "values": {"scene": null, "frame_start": 1, "frame_end": 0, "text": "Essai",
  "text_object": "", "camera_from_scene": false, "camera_x": 0, "camera_y": -12,
  "camera_z": 3, "target_x": 0, "target_y": 0, "target_z": 0.8, "focal": 50,
  "orbit": 60, "light_from_scene": false, "light_object": "",
  "light_color": "#fff1dcff", "light_power": 1500, "engine": "eevee",
  "samples": 16, "transparent": true}}' | python3 main.py
```

Les images sont `/tmp/scene/00001.png` à `00030.png`. Les épreuves du dépôt
sont dans `crates/review/src/extension/generator/tests/blender*.rs`.
