# Un épisode entier, de la suite d'images à l'export

Recette de SV-434 : en dehors de Blender et de la synthèse des voix, tout
le montage d'un épisode court vertical passe par `svarog-mcp`, en
**12 appels**. Elle prolonge `montage.md` (dont « Le principe » vaut
ici entier) avec ce qui est arrivé depuis : les temps de la musique
(SV-452), les mouvements de caméra (SV-431), les transitions (SV-444), les
titres « pop » sur bandeau (SV-426, SV-427), les mots de la voix
(SV-451), le master (SV-475), le contrôle du mix (SV-450), la vignette (SV-448) et les
préréglages verticaux (SV-445). Depuis SV-474, elle prend aussi les
chemins nés du premier vrai épisode : le dossier du projet créé par
`project_new`, le rendu coupé en plans par `split` à une liste, les
temps hors trame arrondis par `snap: "frame"`, `set_track` à plusieurs
champs, le ducking par défaut accordé au contrôle, et la piste du rendu
marquée synthétique pour la déclaration IA.

Chaque appel ci-dessous est exact : mêmes champs, mêmes valeurs que ceux
que rejoue `cmd/svarog-mcp/tests/montage/whole.rs` contre le binaire, sur
des médias lavfi, jusqu'à l'export relu par ffprobe. Seuls changent les
chemins (à adapter, absolus, sous une racine déclarée) et la police : le
test prend la première d'Arial, DejaVu Sans, Liberation Sans que son poste
connaît. Une police absente du poste fait refuser le contrôle du mix et le
rendu en `font_not_found`, qui nomme le calque.

## L'épisode

8 s en 1080 × 1920 à 25 i/s :

- un rendu Blender d'un seul tenant, une suite d'images de 8 s, coupé en
  deux plans à 4 s, liés par une transition ;
- quatre répliques synthétisées, à 0,48 s, 2 s, 3,517 s et 5,04 s — des
  instants tirés des durées des voix, qui ne tombent pas tous sur une
  trame —, dont le texte est connu ;
- une musique à 120 BPM, posée depuis 0,25 s de son fichier (son premier
  temps), baissée sous la voix, fondue à l'entrée et à la sortie ;
- un impact sur la coupe et un « pop » sous le dernier titre, posés par
  leur nom depuis la bibliothèque de bruitages, calés sur les temps de la
  musique ;
- trois gros titres qui entrent en « pop » sur une étiquette jaune, calés
  sur les mesures ;
- des sous-titres mot à mot, le mot dit surligné ;
- un filigrane ;
- des punchs sur les répliques, un tremblement sur la coupe, une
  pulsation sur les mesures.

Six pistes : un clip de chaque piste de texte qui durerait tout l'épisode
chevaucherait les titres (`layer_overlap`), d'où la piste du filigrane.

## Les appels

### 1. Le projet et ses pistes

```json
{"name": "project_new", "arguments": {
  "path": "/episodes/ep12/montage/episode.svarog", "name": "Épisode",
  "frame_rate": "25/1", "resolution": {"width": 1080, "height": 1920},
  "tracks": [
    {"kind": "video", "name": "Vidéo", "synthetic": true}, {"kind": "text", "name": "Titres"},
    {"kind": "text", "name": "Filigrane"}, {"kind": "audio", "name": "Voix"},
    {"kind": "audio", "name": "Musique"}, {"kind": "audio", "name": "Bruitages"}
  ]}}
```

Réponse : `{"created_track_ids": ["0", "1", "2", "3", "4", "5"]}`. Rien à
garder : les pistes se nomment ensuite (`"track": "Voix"`).

- Le dossier `montage/` n'a pas à exister : `project_new` crée ce qui
  manque au-dessus du fichier. Un dossier existant en lecture seule fait
  toujours refuser `unwritable`.
- `"synthetic": true` marque la piste du rendu 3D : le contrôle `ai_label`
  (étape 6) en signale les clips. Un média se marque aussi sans piste, par
  un fichier `{"synthetic": true}` à côté de lui (`N1.wav` → `N1.json`)
  ou de l'un de ses dossiers (`rendu/` → `rendu.json`), sous une racine.

### 2. Le rendu coupé en plans, la transition, les voix, la musique

```json
{"name": "timeline_edit", "arguments": {"op": "batch", "ops": [
  {"op": "overwrite", "track": "Vidéo", "at": "0",
   "source": {"path": "/episodes/ep12/rendu/%05d.png"}},
  {"op": "split", "track": "Vidéo", "at": ["4"]},
  {"op": "set_transition", "track": "Vidéo", "at": "4",
   "kind": "zoom_in", "duration": "0.4"},
  {"op": "overwrite", "track": "Voix", "at": "0.48", "snap": "frame",
   "source": {"path": "/episodes/ep12/voix/N1.wav"}},
  {"op": "overwrite", "track": "Voix", "at": "2", "snap": "frame",
   "source": {"path": "/episodes/ep12/voix/N2.wav"}},
  {"op": "overwrite", "track": "Voix", "at": "3.517", "snap": "frame",
   "source": {"path": "/episodes/ep12/voix/N3.wav"}},
  {"op": "overwrite", "track": "Voix", "at": "5.04", "snap": "frame",
   "source": {"path": "/episodes/ep12/voix/N4.wav"}},
  {"op": "overwrite", "track": "Musique", "at": "0",
   "source": {"path": "/episodes/ep12/musique.wav", "start": "0.25", "duration": "8"},
   "fade_in": "0.5", "fade_out": "1.2"},
  {"op": "set_track", "track": "Musique", "volume": 80,
   "duck": {"under_track": "Voix"}}
]}}
```

Réponse :

```json
{"created_clip_ids": ["12", "13", "14", "15", "16", "17", "18"],
 "created_marker_ids": [], "created_track_ids": [],
 "duration": "8/1", "duration_display": "00:00:08.000", "history_position": 2,
 "snapped": [{"index": 3, "max_offset": "0", "to": "frame"},
             {"index": 4, "max_offset": "0", "to": "frame"},
             {"index": 5, "max_offset": "0.003", "to": "frame"},
             {"index": 6, "max_offset": "0", "to": "frame"}]}
```

**À garder** : `created_clip_ids`, chaque clip une fois, dans l'ordre des
opérations qui en créent — `[0]` le plan 1, `[1]` le plan 2, `[2..6)` les
voix, `[6]` la musique. L'étape 3 en a besoin.

- Une suite d'images se pose par son motif, sans encodage, à la cadence de
  la timeline (SV-433). Une image manquante est refusée en `sequence_gap`.
- **Un rendu d'un seul tenant se coupe en ses plans** : `split` prend une
  liste d'instants (`["4", "9.5", …]`), coupés en un pas ; le clip posé
  devient ses morceaux dans `created_clip_ids`. Hors d'un lot,
  `media_import` le fait d'un appel : `{"path": "…/rendu/%05d.png",
  "track": "Vidéo", "cuts": ["4"]}`, ou `"cuts": "…/cuts.json"` (une liste,
  ou `{"cuts": [...]}`, en chaînes ou en secondes), un clip par plan, bout
  à bout. `"default_transition": {"shape": "cross_fade", "duration":
  "0.5"}` pose en plus la transition sur chaque coupe, dans le même pas
  d'historique (SV-490) ; une durée plus longue que la moitié du plus
  court des deux plans voisins y est ramenée, et `transitions_clamped` le
  dit.
- **La transition demande de la marge** : elle est à cheval sur la coupe,
  et chaque plan doit porter au-delà de sa borne la moitié de sa durée, une
  trame de plus au plus. Deux plans coupés dans un même rendu l'ont
  d'office, chacun continuant dans l'autre. Deux rendus séparés doivent la
  porter : rendre 4,4 s pour 4 s jouées, et poser le second depuis 0,4 s.
  Sans marge, la pose aboutit et c'est le rendu qui échoue en
  `transition_without_handle`. Les 23 formes : `cross_fade`,
  `dip_to_black`, `dip_to_white`, `wipe_from_*`, `slide_from_*`,
  `push_from_*` (`left`, `right`, `top`, `bottom`), `zoom_in`,
  `circle_open`, `circle_close`, `dissolve`, `blur`, `pixelize`,
  `curtain_horizontal`, `curtain_vertical`. Une extension active en
  ajoute (SV-552) : `kind` est alors sa référence,
  `{"extension": "transitions-plus", "transition": "vent-droite"}`, et
  `timeline_inspect` la rend sous la même forme
  (`docs/extensions/transitions.md`). Son paquet désinstallé, elle reste
  au projet et se rend en fondu enchaîné.
- Un fichier sans `duration` se joue en entier : les voix et le rendu
  n'en ont pas.
- **`snap: "frame"` arrondit à la trame la plus proche** chaque temps hors
  trame de l'opération (position, début et durée de la source), au lieu
  du refus `off_frame`, qui reste le défaut ; `snapped` dit, par rang,
  l'écart le plus grand appliqué (`max_offset`, en secondes). Ici 3,517 s
  passe à 3,52 s. Il vaut aussi pour `split`, `move`, `set_marker` et les
  calques de `text_layer_edit` (début et durée).
- La musique est fondue à la pose ; `set_track` règle d'un pas son volume
  et son ducking, plusieurs champs à la fois. Sans `depth`, le ducking
  baisse de 9 dB, la baisse même que le contrôle `music_not_ducked` exige :
  les deux sont une seule valeur.

### 3. Les bruitages sur les temps, les punchs, le tremblement, la pulsation

Les repères de la musique sont lus sur la timeline d'avant l'appel : une
musique posée dans le même lot n'aimante pas encore. D'où ce second lot,
qui prend aussi les identifiants de l'étape 2 (`"12"`, `"13"`, `"18"`
ici).

```json
{"name": "timeline_edit", "arguments": {"op": "batch", "ops": [
  {"op": "add_sfx", "name": "impact", "at": "3.93", "snap": "beat"},
  {"op": "add_sfx", "name": "pop", "at": "6.1", "snap": "beat", "gain_db": -3},
  {"op": "set_clip", "clip_id": "12",
   "motion": {"punch": [{"at": "0.48"}, {"at": "2"}]}},
  {"op": "set_clip", "clip_id": "13", "motion": {
     "punch": [{"at": "5.04", "strength": 18}],
     "shake": [{"at": "4", "duration": "0.5"}],
     "pulse": {"at": "bars", "music_clip_id": "18"}}}
]}}
```

Réponse :

```json
{"created_clip_ids": ["21", "22"], "created_marker_ids": [], "created_track_ids": [],
 "duration": "8/1", "duration_display": "00:00:08.000", "history_position": 3,
 "snapped": [{"at": "4", "index": 0, "moved": "0.07", "to": "beat"},
             {"at": "6", "index": 1, "moved": "-0.1", "to": "beat"}]}
```

- Les bruitages se posent **par leur nom** (SV-476), chacun séparé sur la
  piste « Bruitages » : pas de wav pré-mixé à synthétiser, et l'aimant
  comme `undo` les voient un par un. Quinze noms, quatre variantes
  chacun, générés au premier usage ; `media_list {library: "sfx"}` les
  liste. Sans `variant`, la variante se tire de `name` et `at` : le même
  appel pose la même. Dans un lot, la piste « Bruitages » doit exister
  avant, d'où sa création à l'étape 1. Le format du dossier, pour y
  ajouter ses sons : [`bruitages.md`](bruitages.md).
- `snap` (`beat`, `bar`, `drop`) pose `at` sur le repère le plus proche,
  à une demi-période au plus ; `snapped` dit où, et de combien, par rang
  dans le lot. Plus loin rien ne bouge, et l'entrée porte `missed`.
- Les instants de `motion` sont ceux de la piste. `punch` : force 14 par
  défaut, retombée en 0,6 s. `shake` : force 40 par défaut. `pulse.at:
  "bars"` bat sur les temps forts du clip `music_clip_id`, lus au moment de
  l'appel. Un `set_clip` règle un seul champ : `motion` en est un, qui
  porte les trois ; chaque membre nommé remplace la liste entière.

### 4. Les gros titres « pop » et le filigrane

```json
{"name": "text_layer_edit", "arguments": {"op": "batch", "ops": [
  {"op": "create", "track": "Titres", "content": "UN",
   "range": {"start": "1.9", "duration": "1.2"}, "snap": "bar",
   "preset": "badge", "placement": "upper_third", "entrance": {"kind": "pop"},
   "style": {"font_family": "Montserrat Black", "size_px": 120, "align": "center"}},
  {"op": "create", "track": "Titres", "content": "DEUX",
   "range": {"start": "4.1", "duration": "1.2"}, "snap": "bar",
   "preset": "badge", "placement": "upper_third", "entrance": {"kind": "pop"},
   "style": {"font_family": "Montserrat Black", "size_px": 120, "align": "center"}},
  {"op": "create", "track": "Titres", "content": "TROIS",
   "range": {"start": "6.1", "duration": "1.2"}, "snap": "beat",
   "preset": "badge", "placement": "upper_third", "entrance": {"kind": "pop"},
   "style": {"font_family": "Montserrat Black", "size_px": 120, "align": "center"}},
  {"op": "create", "track": "Filigrane", "content": "@chaine",
   "range": {"start": "0", "duration": "8"}, "placement": "bottom",
   "style": {"font_family": "Montserrat Black", "size_px": 40, "color": "#ffffffb3",
             "align": "center", "outline": {"color": "#000000ff", "width_px": 3}}}
]}}
```

Réponse :

```json
{"created_layer_ids": ["23", "24", "25", "26"],
 "duration": "8/1", "duration_display": "00:00:08.000", "history_position": 4,
 "snapped": [{"at": "2", "index": 0, "moved": "0.1", "to": "bar"},
             {"at": "4", "index": 1, "moved": "-0.1", "to": "bar"},
             {"at": "6", "index": 2, "moved": "-0.1", "to": "beat"}]}
```

- `snap` déplace le début du calque et garde sa durée.
- `entrance: {"kind": "pop"}` : le titre paraît plus grand d'un quart puis
  revient, en 0,12 s par défaut arrondie à l'image près — 3 images à 24 i/s,
  4 à 30 i/s (`duration`, de 0,1 à 2 s, la garde telle quelle). Les autres
  gestes : `fade`, `slide_up`, `slide_down`, `slide_left`, `slide_right`,
  `zoom`, `bounce`, `typewriter` ; `exit` prend les mêmes.
- `badge` : texte presque noir sur une étiquette jaune pleine, coins
  arrondis d'un cinquième du corps, bordure noire fine, sans contour ni
  ombre — l'étiquette « STEP 1 » des épisodes. `pill` fait de même sur une
  gélule blanche. Un autre fond : `background` en `#rrggbbaa`,
  `box_radius_px` pour les coins, `box_padding_px` pour la marge — 0,35 ×
  le corps si elle n'est pas donnée.
- Les champs nommés du style passent toujours après le modèle : un fond
  déjà posé reste quand un modèle est appliqué ensuite, et il coupe alors
  le contour et l'ombre du modèle, qui ne portent jamais sur le fond.

### 5. Les sous-titres mot à mot surlignés

Le texte de chaque réplique est connu, puisqu'il a été synthétisé : il est
aligné sur la voix, un texte par clip de la piste, dans leur ordre. Le
serveur trouve le temps de chaque mot lui-même, en un appel (SV-451).

```json
{"name": "subtitles_set", "arguments": {"language": "fr", "mode": "burn_in",
  "words": {"from_track": "Voix", "texts": [
    "Première réplique.", "Deuxième réplique.",
    "Troisième réplique.", "Quatrième réplique."]},
  "style": {"font": "Montserrat Black", "size": 78, "margin": 575, "preset": "episode",
            "karaoke": {"words_per_group": 3, "accent": "#ffd400ff", "scale_percent": 113,
                        "entrance": "pop", "uppercase": true, "word_pop": true,
                        "max_width_percent": 80}}}}
```

Réponse : la langue, le mode et le style relus (`"languages": ["fr"]`).

- `size` est la hauteur réelle en pixels : la même que `size_px` d'un
  titre, capitales comprises.
- Les mots non dits restent à leur corps ; le mot dit grossit à
  `scale_percent` sans pousser ses voisins. Les groupes sont équilibrés :
  cinq mots par deux donnent trois et deux, et un mot seul rejoint son
  voisin sauf en fin de phrase.
- `max_width_percent` (de 30 à 100, 80 par défaut) : au-delà, le groupe
  passe à la ligne, coupé sans laisser un mot seul quand c'est possible.

Les deux voies de `from_track` :

- **alignée** (ci-dessus) : `texts`, un par clip, ou `text`, un seul pour
  toute la piste. Les sous-titres écrivent ce texte-là, mot pour mot ; un
  mot que le moteur n'entend pas est placé entre ses voisins ;
- **transcrite** : `{"from_track": "Voix"}` seul, quand le texte n'est pas
  connu. Les sous-titres écrivent ce que whisper a entendu.

Les deux passent par whisper.cpp (`model`, `base` par défaut, téléchargé
une fois). Un serveur construit sans lui, comme celui de la CI, refuse en
`no_transcriber` (`details.feature: "whisper"`) ; `just app` en construit
un qui transcrit. Hors ligne sans modèle, le refus est `model_missing`.
Sur l'un de ces refus, l'agent donne les mots lui-même, chacun avec son
intervalle sur la timeline, dans le même appel par ailleurs, ce qui coûte
un appel de plus :

```json
{"name": "subtitles_set", "arguments": {"language": "fr", "mode": "burn_in",
  "words": [
    {"text": "Première", "start": "0.480", "end": "0.920"},
    {"text": "réplique.", "start": "0.920", "end": "1.360"},
    {"text": "Deuxième", "start": "2.000", "end": "2.440"},
    {"text": "réplique.", "start": "2.440", "end": "2.880"},
    {"text": "Troisième", "start": "3.517", "end": "3.957"},
    {"text": "réplique.", "start": "3.957", "end": "4.397"},
    {"text": "Quatrième", "start": "5.040", "end": "5.480"},
    {"text": "réplique.", "start": "5.480", "end": "5.920"}],
  "style": {"font": "Montserrat Black", "size": 78, "margin": 575, "preset": "episode",
            "karaoke": {"words_per_group": 3, "accent": "#ffd400ff", "scale_percent": 113,
                        "entrance": "pop", "uppercase": true, "word_pop": true,
                        "max_width_percent": 80}}}}
```

Pour caler autre chose sur un mot (un titre sur « TROIS », un bruitage sur
une syllabe), `media_analyze` rend les mêmes temps sans rien attacher, en
colonnes `text`, `starts`, `ends`, `confidence` :
`{"name": "media_analyze", "arguments": {"op": "words", "track": "Voix", "texts": [...]}}`.
Il n'est pas compté ici : la recette n'en a pas besoin.

### 6. Le master

```json
{"name": "audio_edit", "arguments": {"op": "master_set", "lufs": -14, "true_peak": -1}}
```

Réponse : `{"history_position": 5, "master": {"lufs": -14.0, "true_peak":
-1.0}, "next_redo": null, "next_undo": "master_set", "redo_position": 0}`.

**Un seul appel remplace les essais de volume.** Sans master, atteindre
−14 LUFS demandait de régler chaque piste, de contrôler, puis de
recommencer : trois essais pour un épisode. Avec lui, l'export mesure le
mix entier (`ebur128`), pose le gain qui l'amène à la cible à 0,5 LU près,
puis un limiteur à anticipation (`alimiter`, suréchantillonné à 192 kHz)
tient les crêtes vraies sous le plafond, mesurées après l'encodage AAC.
Les volumes des pistes restent ce qu'ils sont : ils règlent l'équilibre
entre la voix et la musique, plus la sonie de l'ensemble. La fenêtre fait
entendre le même gain en lecture, sans le limiteur. `timeline_undo` le
défait ; `{"op": "master_set"}` sans champ le retire. `render_start` sur
`tiktok`, `reels`, `shorts` ou `square_1080` d'un projet sans master
avertit en `no_master` et propose ces deux valeurs.

### 7. Le contrôle du mix et les conseils avant de publier

```json
{"name": "timeline_inspect", "arguments": {"checks": true, "network": "tiktok"}}
```

Réponse, sur les médias du test (`advice` abrégé à son dernier conseil) :

```json
{"alerts": [
  {"code": "dialogue_gap", "start": "1.36", "end": "2",
   "track_ids": ["3"], "clip_ids": ["14", "15"]},
  {"code": "dialogue_gap", "start": "2.88", "end": "3.52",
   "track_ids": ["3"], "clip_ids": ["15", "16"]},
  {"code": "dialogue_gap", "start": "4.4", "end": "5.04",
   "track_ids": ["3"], "clip_ids": ["16", "17"]}],
 "advice": [ …,
  {"code": "ai_label", "verdict": "review", "source": "consensus", "at": "0",
   "clip_ids": ["12", "13"],
   "note": "Contenu généré dans le montage (voix de synthèse, média ou piste marqués synthétiques) : coche la déclaration de contenu IA en publiant"}],
 "count": 3, "integrated_lufs": -14.1, "network": "tiktok", "true_peak_dbtp": -1.0}
```

Le contrôle mesure le mix **après le master** : `integrated_lufs` est ce
que l'export rendra — le mix seul mesure −20,2 LUFS, l'export relu par
`ebur128` −14,1 LUFS et −1,0 dBTP —, et aucune alerte `loudness` ne
signale une sonie que le master corrige ; seule une crête que le limiteur
ne retiendrait pas reste signalée. Aucune `music_not_ducked` : le ducking
par défaut de l'étape 2 tient le seuil par défaut, qui est la même valeur. `ai_label` nomme les deux plans
de la piste marquée synthétique. Les autres
alertes se lisent avant d'exporter ; une correction est un lot de plus
(`set_clip` `volume` d'un clip, `set_track` `volume` d'une piste, `move`
d'une réplique), suivi d'un nouveau contrôle. Codes et seuils :
`montage.md`, fin de « L'épisode ».

Le sujet d'un plan se protège des titres par `avoid`, en pour cent de
l'image, pour toute la vidéo ou le temps d'un plan (`clip_id`) :
`{"checks": true, "avoid": [{"x": 30, "y": 35, "w": 40, "h": 30}]}`. Un
titre posé dessus donne l'alerte `text_over_subject` (`layer_id`), des
sous-titres incrustés `subtitles_over_subject`. Avec
`"network": "tiktok"`, le conseil `safe_zone` ajoute `suggested`, une place
libre par titre (`target` son identifiant) et pour les sous-titres
incrustés (`target: "subtitles"`, `y` le bas du texte), hors de
l'interface et des zones à éviter ; `"fix": true` les y pose, en
écritures que `timeline_history` défait. Ni l'un ni l'autre n'est compté
ici : la recette place déjà ses textes.

Un sujet qui bouge — le visage d'un gros plan 3D — se donne par le
fichier de suivi que Blender écrit, image par image :
`{"checks": true, "avoid": [{"track_file": "/episodes/ep12/suivi/plan3.json",
"media_id": "7"}], "fix": true}`. Chaque réplique incrustée prend une
seule hauteur pour toute sa durée, la plus proche de la sienne hors du
sujet, dans la zone sûre du réseau s'il est donné ; `warnings` nomme
celles qu'aucune place ne dégage. Format, règle et refus :
`montage.md`, « Un sujet qui bouge ». Une hauteur se pose aussi à la main,
sous `style.positions` de `subtitles_set`.

### 8. La vignette

```json
{"name": "preview", "arguments": {"op": "frame", "at": "2.5",
  "output": "/episodes/ep12/vignette.png", "subtitle_language": "fr"}}
```

Réponse : `{"at": "62/25", "at_display": "00:00:02.480", "format": "png",
"width": 1080, "height": 1920, "media_id": null, "output": "…/vignette.png"}`.
La trame qui contient `at`, au cadre entier, écrite en PNG ; aucune image
dans la réponse. Elle porte les plans, les mouvements, les calques et,
avec `subtitle_language`, les sous-titres incrustés, mot surligné compris :
pixel pour pixel la trame de l'export au même instant (SV-455). Sans
`subtitle_language`, comme le rendu, elle n'en porte aucun.

### 9. La sauvegarde

```json
{"name": "project_save", "arguments": {}}
```

### 10. L'export

```json
{"name": "render_start", "arguments": {"output": "/episodes/ep12/episode.mp4",
  "preset": "tiktok", "subtitle_language": "fr"}}
```

Réponse : `{"render_id": "2"}`. **À garder.** `tiktok`, `reels` et `shorts`
encodent pareil (H.264 1080 × 1920 à 10 Mbit/s, AAC 128 kbit/s, MP4) et
exigent un projet en 1080 × 1920. Sans `subtitle_language`, le rendu ne
porte aucun sous-titre.

Pour livrer aussi la vidéo sans musique — le son tendance se pose dans
TikTok —, le même appel porte `"variants": [{"name": "sans_musique",
"mute": ["Musique"]}]` : `episode.sans_musique.mp4` s'écrit à côté, son
master mesuré sans la musique, et `renders` donne le `render_id` de chaque
fichier. `"stems": true` ajoute un WAV par piste (`montage.md`, SV-484).

Si le son tendance doit guider les coupes, il se pose sur une piste audio
marquée `"guide": true` (`set_track`) : entendu en lecture, il n'entre
dans aucun de ces fichiers, et `timeline_inspect` donne dans
`guide_passage.says` le passage à choisir dans TikTok, par exemple
« dans TikTok, choisis le passage qui commence à 0:12.4 » (`montage.md`,
SV-485).

La couverture part avec le même appel : `"cover": {"at": "3.5", "title":
"Trois astuces de montage", "preset": "badge"}` écrit `episode.cover.png`
en 1080 × 1920, l'image à 3,5 s et le titre hors de l'interface de TikTok ;
`cover.output` de la réponse en donne le chemin (`montage.md`, SV-488).

### 11. Le suivi

```json
{"name": "render_status", "arguments": {"render_id": "2"}}
```

Réponse, en cours : `{"renders": [{"id": "2", "status": "running",
"progress": {"percent": 53, …}, …}]}` ; finie :

```json
{"next_cursor": null, "renders": [{"id": "2", "status": "done", "error": null,
  "progress": null, "result": {"file_name": "episode.mp4",
  "duration": "8/1", "duration_display": "00:00:08.000",
  "elapsed": "11137/500", "elapsed_display": "00:00:22.274"}}]}
```

À rappeler tant que `status` vaut `queued` ou `running` : compté une fois
ici, un appel de plus par relève. L'export de 8 s a pris 22 s sur le poste
du test ; une relève toutes les 5 à 10 s suffit. `failed` porte le refus
dans `error` (`transition_without_handle`, `font_not_found`…).

### 12. La fermeture

```json
{"name": "project_close", "arguments": {}}
```

## Le compte

| étape | outil | ce qu'il fait |
|---:|---|---|
| 1 | `project_new` | projet vertical et son dossier, six pistes, le rendu marqué synthétique |
| 2 | `timeline_edit` | rendu coupé en 2 plans, transition, 4 voix sur la trame, musique fondue, réglée et baissée |
| 3 | `timeline_edit` | 2 bruitages sur les temps, punchs, tremblement, pulsation |
| 4 | `text_layer_edit` | 3 titres « pop » sur étiquette `badge`, filigrane |
| 5 | `subtitles_set` | sous-titres mot à mot surlignés |
| 6 | `audio_edit` | master à −14 LUFS et −1 dBTP |
| 7 | `timeline_inspect` | contrôle du mix après master, conseils `tiktok` |
| 8 | `preview` | vignette |
| 9 | `project_save` | sauvegarde |
| 10 | `render_start` | export `tiktok`, mesuré puis limité |
| 11 | `render_status` | suivi jusqu'à `done` |
| 12 | `project_close` | fermeture |

**12 appels** sur un serveur qui transcrit, plus un `render_status` par
relève. Sur un serveur qui ne transcrit pas, l'étape 5 coûte un appel de
plus (le refus, puis les mots donnés) : 13, ou 12 si l'agent sait
d'avance que son serveur ne transcrit pas et donne les mots d'emblée. Une correction après le
contrôle du mix coûte deux appels (le lot, puis le contrôle).

Le compte nominal ne bouge pas avec SV-474 : ce qui coûtait, c'étaient les
allers-retours hors recette. Avant, chacun de ces cas valait un refus,
puis un appel corrigé : un dossier de projet absent (`unwritable`), un
temps hors trame (`off_frame`, un par temps), un `set_track` à deux champs
(`exclusive_params`), une coupe de plus du rendu (un `split` par plan, ou
deux rendus et leur marge), un ducking dont la profondeur s'écrivait à
la main pour tomber sur le seuil du contrôle (la fenêtre posait 12 dB, le
contrôle en exigeait 9). Ils passent désormais du premier coup.

Le test compare la suite des outils qu'il appelle à ce tableau et vérifie
le total annoncé ici ; il échoue si l'une change sans l'autre :

```bash
SVAROG_REQUIRE_FFMPEG=1 cargo nextest run -p svarog-mcp-server --test montage whole
```

## Ce qui n'est pas encore possible

- `avoid` se donne à chaque contrôle : le projet ne le garde pas, mais
  les hauteurs que `fix` pose pour un sujet qui bouge, si.

- Les repères d'une musique posée dans un lot ne servent qu'au lot
  suivant : `snap` coûte un appel séparé de la pose de la musique.
- `set_clip` demande l'identifiant du clip : les mouvements de caméra ne
  se posent pas dans le lot qui pose le plan.
