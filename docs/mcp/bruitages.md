# La bibliothèque de bruitages (SV-476)

Des bruitages séparés, rangés par nom, que l'agent pose d'un appel
(`timeline_edit {op: "add_sfx"}`) et que la fenêtre montre dans sa
bibliothèque, catégorie « Bruitages ». Ce document dit le format du
dossier, pour l'utilisateur qui y dépose ses sons et pour la génération
par un fournisseur (SV-472), qui y rangera les siens.

## Où

`<données>/bibliotheque/Bruitages/`, `<données>` étant le répertoire de
données de Svarog (`SVAROG_DATA_DIR`, sinon celui du système :
`~/.local/share/svarog` sous Linux). Le serveur et la fenêtre lisent le
même dossier.

## Le format

```text
Bruitages/
  .svarog-bruitages      version de la génération qui a rempli le dossier
  whoosh/                un dossier par nom : le nom est celui du dossier
    whoosh-1.wav         variantes générées, numérotées à partir de 1
    whoosh-2.wav
    whoosh-3.wav
    whoosh-4.wav
    vent-du-nord.flac    un son déposé : variante 5
  claquement/            un dossier neuf : un nom de plus
    porte.wav
  cloche.mp3             un fichier à la racine : le nom « cloche »
```

- **Un nom** est un dossier, ou un fichier son posé à la racine (son nom
  sans extension, privé d'un dernier `-<chiffres>` : `cloche-2.mp3` est
  une variante de `cloche`).
- **Les variantes** d'un nom sont ses fichiers son : `wav`, `flac`, `mp3`,
  `ogg`, `opus`, `m4a`, `aif`, `aiff`. D'abord ceux qui s'écrivent
  `<nom>-<n>.<ext>`, par `n` croissant, puis les autres par ordre
  alphabétique sans égard à la casse. `variant: 2` désigne la deuxième.
  Un son déposé ne décale donc jamais le rang d'une variante numérotée.
- **Les fichiers cachés** (un point en tête) et ceux qui ne sont pas du
  son sont ignorés : un fichier en cours d'écriture se nomme
  `.<nom>.partial` et n'est renommé qu'une fois entier.
- **Le disque fait foi.** Aucun index : un son déposé paraît à la lecture
  suivante, un son retiré disparaît.

## La génération de Svarog

Au premier usage (premier `add_sfx`, `media_list {library: "sfx"}`, ou la
catégorie ouverte dans la fenêtre), Svarog écrit quatre variantes de
quinze noms : `whoosh`, `swoosh`, `boom`, `impact`, `thud`, `pop`,
`click`, `boing`, `sizzle`, `rumble`, `riser`, `downlifter`, `ding`,
`glitch`, `scratch`. Rien n'est livré dans le dépôt ni téléchargé.

- **Synthèse en Rust** (`crates/media/src/sfx/`), pas par ffmpeg : les
  filtres et `aevalsrc` changent d'une version de ffmpeg à l'autre, et
  les octets d'une génération en dépendraient. Bruit à graine,
  biquads balayés, glissements de hauteur, couches, saturation douce,
  salle courte (quatre peignes, deux passe-tout).
- **Déterministe** : deux générations écrivent les mêmes octets.
- **Propre** : WAV PCM 16 bits mono 48 kHz, composante continue retirée,
  queue sous -66 dB coupée, fondu d'une milliseconde à l'entrée et de
  douze à la sortie, crête à -1 dBFS.
- **Sans rien écraser** : un fichier déjà là, même retouché, reste tel
  quel. La marque `.svarog-bruitages` porte la version des recettes ;
  tant qu'elle est la même, le dossier n'est plus touché, et une variante
  retirée ne revient pas. Une version nouvelle écrit les variantes qui
  manquent.

## Pour un fournisseur (SV-472)

Une génération par un fournisseur range ses résultats dans le même
dossier, sans autre index :

1. Le dossier du nom demandé, créé s'il manque (`Bruitages/<nom>/`).
   Le nom suit la règle des identifiants de bruitage : minuscules,
   chiffres et tirets, sans espace.
2. Un fichier par résultat, sous un nom qui ne commence pas par
   `<nom>-<chiffres>` (ces noms sont réservés à la génération de Svarog) :
   par exemple `<nom>-<fournisseur>-<identifiant>.wav`. Il se range ainsi
   après les variantes générées, sans les décaler.
3. Écrit sous `.<fichier>.partial`, puis renommé : la fenêtre et le
   serveur ne voient jamais un fichier à demi écrit.
4. Jamais d'écrasement : un nom de fichier déjà pris en reçoit un autre.
5. La provenance (fournisseur, invite, date), si elle est gardée, va dans
   un fichier caché à côté (`.<fichier>.json`), que la liste ignore.

C'est ce que fait « Ajouter à la bibliothèque » sur une carte de l'onglet
Générer : `Bruitages/whoosh-doux/whoosh-doux-elevenlabs-1.mp3`, le nom
tiré de l'invite, la provenance à côté. Le résultat se pose ensuite par
`add_sfx {name: "whoosh-doux"}`. `media_import {generate}`, lui, range son
son dans `generer/` à côté du projet et l'importe : un son qu'un agent
veut réutiliser par son nom se range ici à la main, par la fenêtre, ou
par `media_import {sfx_library}` (ci-dessous).

## Ranger un dossier de sons (SV-489)

Un pack de bruitages enregistrés, libres de droits, se range d'un geste :
dans la fenêtre, Bibliothèque › Bruitages › « Ajouter un dossier… », un
nom tapé puis le dossier choisi ; ou par l'agent :

```json
{"name": "media_import", "arguments": {"sfx_library": {
  "dir": "/home/moi/Sons/pack-impacts", "name": "impact"}}}
```

- **`dir`** : un dossier absolu sous une racine du serveur, 200 fichiers au
  plus. Ses fichiers son (`wav`, `flac`, `mp3`, `ogg`, `opus`, `m4a`,
  `aif`, `aiff`), par ordre de nom ; ses sous-dossiers et fichiers cachés
  ne sont pas parcourus. **Il n'est que lu** : rien n'y est écrit, renommé
  ni retouché.
- **`name`** : la règle des identifiants, minuscules, chiffres et tirets,
  64 au plus. Un nom qui existe, généré ou non, reçoit les sons à la
  suite des siens.
- **Chaque son** est décodé par ffmpeg (premier flux audio, 48 kHz, mono
  ou stéréo, plus de deux canaux mixés en stéréo, deux minutes au plus),
  puis :
  - **silences de bord coupés** : une trame est audible quand un de ses
    canaux dépasse **-60 dB sous la crête du son** (soit -61 dBFS une fois
    normalisé) ; 5 ms sont gardées avant la première trame audible et
    20 ms après la dernière, fondues en demi-cosinus pour que la coupe ne
    claque pas. Un son dont la crête n'atteint pas -90 dBFS est refusé,
    silencieux ;
  - **crête ramenée à -1 dBFS**, comme un son généré ; rien d'autre n'est
    retouché ;
  - écrit en WAV PCM 16 bits, sous `.<fichier>.partial` puis renommé.
- **Les noms rangés** : `Bruitages/<nom>/<nom>-<rang>-<source>.wav`, le
  rang sur trois chiffres à la suite du plus grand déjà rangé sous ce nom
  (`impact-001-metal.wav`, puis `impact-002-…`), la source en minuscules
  et tirets. Jamais `<nom>-<n>.wav`, réservé à la génération : les sons
  rangés viennent après les générés, dans l'ordre d'entrée. **Un fichier
  déjà là n'est jamais écrasé** : un second import du même dossier
  numérote à la suite (`impact-003-…`), et un nom pris fait avancer le
  rang.
- **Un fichier refusé n'arrête pas le lot** : extension qui n'est pas du
  son, fichier illisible ou sans flux audio, silencieux, trop long, ou lien
  qui sort des racines.

La réponse :

```json
{"name": "impact",
 "shelved": [{"variant": 5, "file_name": "impact-001-metal.wav",
   "source_file": "Metal.wav", "duration": "25201/48000",
   "duration_display": "00:00:00.525", "source_peak_db": -6.0}],
 "declined": [{"source_file": "notes.txt",
   "reason": "pas un son (extension « txt »)"}]}
```

`variant` est le rang qu'`add_sfx` compte : `{"op": "add_sfx", "name":
"impact", "variant": 5, "at": "3"}` pose ce son comme un son généré. Un
son déposé à la main plus tard sous un nom qui le classe avant peut
décaler ce rang : `media_list {library: "sfx"}` dit l'ordre courant.
Refus de l'appel : `path_outside_roots` (dossier hors racines),
`invalid_params` (nom hors règle, plus de 200 fichiers, `path`,
`generate`, `track`, `at`, `cuts`, `snap` ou `frame_rate` donnés avec),
`not_found`, `sfx_unavailable` (bibliothèque qui ne s'écrit pas).

## Les appels

```json
{"name": "media_list", "arguments": {"library": "sfx"}}
```

rend `{"dir": "…/Bruitages", "sounds": [{"name": "boing", "variants": 4,
"files": ["boing-1.wav", …]}, …]}`, sans projet ouvert.

```json
{"name": "timeline_edit", "arguments": {"op": "add_sfx", "name": "whoosh",
 "at": "3.93", "variant": 2, "gain_db": -6, "snap": "beat"}}
```

- `name` : un nom de la liste ; inconnu, refusé en `unknown_sfx`, avec
  `details.available`, les noms connus.
- `variant` : le rang, à partir de 1 ; sans lui, tiré de `name` et de
  `at` tels qu'écrits : le même appel pose toujours la même variante,
  deux instants en posent des différentes.
- `gain_db` (de -60 à +12) ou `volume` (en centièmes), pas les deux.
- `snap` : `frame` arrondit à la trame, `beat`, `bar`, `drop` aimantent
  sur la musique (avec `music_clip_id` au besoin), comme `overwrite`.
- Le bruitage va sur la piste « Bruitages », créée au besoin dans le même
  pas d'historique. Le fichier est copié sous `bruitages/`, à côté du
  projet, nom en tête (`boom-grave.wav`) : le projet garde ses sons.
- Dans un lot, `add_sfx` est réécrit à son rang ; la piste « Bruitages »
  doit alors exister avant le lot, un lot ne nommant pas ce qu'il crée.
