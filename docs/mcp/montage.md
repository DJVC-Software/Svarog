# Monter une vidéo en quelques appels

Ce document est une recette pour l'agent qui monte une vidéo par le serveur
`svarog-mcp` en dépensant le moins de tokens possible (SV-430, SV-441). Il
suppose les racines déclarées (`claude-code.md`, « Les racines, d'abord ») :
le projet et tous les fichiers sont sous une racine.

Pour un épisode entier — suite d'images, transition, musique calée sur ses
temps, titres « pop », sous-titres tirés de la voix, punchs, contrôle du
mix, vignette et export vertical —, suivre `episode.md` (SV-434), qui
reprend le principe d'ici avec les outils arrivés depuis. Les cinq appels
ci-dessous en restent le noyau, et la mesure de « Ce que ça coûte » sa
comparaison avec l'ancien montage.

## Le principe

Chaque appel coûte deux fois : la requête que l'agent écrit, la réponse
qu'il lit. On en fait le moins possible, et on évite les appels qui ne
montent rien :

- **Pas de `media_import` pour poser un fichier.** `timeline_edit` prend
  `source.path` : le fichier est importé au passage, comme par
  `media_import` (même contenu, même identifiant), une fois par chemin dans
  un lot.
- **Pas d'encodage d'un rendu d'images.** Une suite d'images — un rendu
  Blender en `frames/00001.png…` — se pose comme une vidéo : `source.path`
  (ou `media_import`) prend son motif, `…/frames/%05d.png`, ou son dossier
  (SV-433). Elle se lit à la cadence de la timeline ; pour une autre,
  `media_import` prend `frame_rate` (`"24/1"`) et rend le `media_id` à
  poser. Une image manquante est refusée en `sequence_gap`, avec son
  numéro dans `details.missing`. Proxy, vignette et rendu la lisent comme
  la même suite encodée.
- **Pas d'un `set_transition` par coupe d'un rendu.** `media_import`
  coupé en plans (`track`, `cuts`) prend `default_transition: {shape,
  duration}` (SV-490) : `{"path": "…/rendu/%05d.png", "track": "Vidéo",
  "cuts": ["4", "9.5"], "default_transition": {"shape": "cross_fade",
  "duration": "0.5"}}`. Chaque coupe reçoit la transition dans le même
  pas d'historique que la pose : un `timeline_undo` défait plans et
  transitions. `shape` est l'une des 23 formes du cœur de
  `set_transition` ; une autre est refusée en `unknown_transition_shape`,
  avec `details.available`. Une transition d'extension (SV-552) se pose
  par `set_transition`, pas ici. `duration` s'écrit comme tout temps (`"1/2"`,
  `"0.5"`). **Plus longue que la moitié du plus court des deux plans
  voisins, elle est ramenée à cette moitié** sur cette coupe, sans refus :
  la réponse dit `transitions_set` (combien sont posées) et
  `transitions_clamped` (`[{at, duration}]`, les coupes ramenées). Sans
  `cuts`, `default_transition` est refusé en `invalid_params`.
- **Pas d'outil pour générer un son.** `media_import` prend `generate`
  au lieu de `path` (SV-472) : `{"generate": {"kind": "effect", "prompt":
  "un whoosh court", "provider": "elevenlabs", "duration": "1.5"},
  "track": "Bruitages", "at": "3"}`. Le son est demandé au fournisseur
  que la fenêtre a branché (Réglages › Fournisseurs) et dont elle a
  confirmé un premier envoi, rangé dans `generer/` à côté du projet,
  importé et posé ; la réponse ajoute `generated {provider, kind,
  file_name, cost}`. `kind` vaut `voice`, `effect` ou `music` ;
  `reference` (un son d'exemple sous une racine) et `voice` si le
  fournisseur les prend. Refus : `provider_unplugged`,
  `provider_unconfirmed`, `example_unsupported`, `generation_failed`.
- **Pas d'outil pour un média généré par une extension.** `media_import`
  prend `recipe` au lieu de `path` (SV-512) : `{"recipe": {"extension":
  "graphes", "generator": "barres", "values": {"title": "Budget"},
  "duration": "4"}, "track": "Titres"}` pose la recette d'un générateur
  que l'utilisateur a activé dans Réglages, rend aussitôt `media_id` et le
  clip, et génère en arrière-plan ; `{"recipe": {"media_id": "…",
  "values": {…}}}` la règle, et une recette inchangée ne régénère rien.
  `media_info` dit `generated.state`. Refus : `generator_unavailable`,
  `invalid_params` avec `details.parameter` = `recipe.values.<nom>` ; un
  rendu qui cite une recette jamais générée est refusé en
  `not_generated`, `details.media_ids`. Voir
  [`generateurs.md`](../extensions/generateurs.md).
- **Pas d'outil pour ranger de vrais bruitages.** `media_import` prend
  `sfx_library` au lieu de `path` (SV-489) : `{"sfx_library": {"dir":
  "/…/pack-impacts", "name": "impact"}}` range chaque son du dossier
  comme une variante d'`impact` dans la bibliothèque, sans projet ouvert
  et sans rien importer ; `add_sfx {name: "impact", variant: n}` les pose
  ensuite. Voir [`bruitages.md`](bruitages.md#ranger-un-dossier-de-sons-sv-489).
- **Pas de `media_info` pour la durée.** Une `source` sans `duration` joue
  tout le média depuis `start` (zéro par défaut), arrondi à la trame
  d'en dessous. Si l'agent veut la durée quand même, `media_import` la rend
  déjà dans `info`.
- **Pas d'`add_track` un par un, ni de `timeline_inspect` pour retrouver
  les pistes.** `project_new` prend `tracks` et rend `created_track_ids` ;
  ensuite, une piste se désigne par son nom exact, `track: "Voix"`, partout
  où `track_id` est admis (`timeline_edit`, `timeline_inspect`,
  `text_layer_edit` `create`, `duck.under_track`). Un nom absent est refusé
  en `unknown_track_name`, un nom porté par deux pistes en
  `ambiguous_track_name` (qui liste leurs identifiants).
- **Pas de conversion en trames.** Un temps s'écrit aussi en secondes
  décimales, en chaîne : `"1.48"`, `"12"`, `"-0.5"` (ADR 0020). Il doit
  toujours tomber sur une trame pour une position de clip ou de calque :
  `"0.03"` à 25 i/s est refusé en `off_frame`, qui nomme la trame qui le
  contient. Un nombre JSON (`1.48`) reste refusé.
- **Un lot plutôt qu'un appel par opération.** `timeline_edit` et
  `text_layer_edit` prennent `{"op": "batch", "ops": [...]}` : chaque
  élément est un appel seul, joués dans l'ordre, tout ou rien, un seul pas
  d'historique. Un nom de piste se résout quand son opération se joue : une
  piste ajoutée plus tôt dans le lot se nomme déjà.
- **Le clip réglé à la pose.** `insert` et `overwrite` prennent `volume`,
  `fade_in` et `fade_out`, comme `set_clip` : pas de second appel qui
  demanderait l'identifiant du clip posé.

## L'épisode, en cinq appels (six avec la fermeture)

Une vidéo, quatre répliques à leurs instants, une musique baissée sous la
voix et fondue en sortie, des bruitages, trois titres, un filigrane sur sa
piste, des sous-titres incrustés, puis la sauvegarde. Les chemins sont à
adapter ; ils doivent être absolus.

1. Le projet et ses pistes :

```json
{"name": "project_new", "arguments": {
  "path": "/episodes/ep12/montage.svarog", "name": "Épisode 12",
  "frame_rate": "25/1", "resolution": {"width": 1080, "height": 1920},
  "tracks": [
    {"kind": "video", "name": "Vidéo"}, {"kind": "text", "name": "Titres"},
    {"kind": "text", "name": "Filigrane"}, {"kind": "audio", "name": "Voix"},
    {"kind": "audio", "name": "Musique"}, {"kind": "audio", "name": "Bruitages"}
  ]}}
```

Réponse : `{"created_track_ids": ["1", "2", "3", "4", "5", "6"]}`. L'agent
n'a pas besoin de ces identifiants : les noms suffisent.

2. Tous les clips, la musique fondue en sortie et baissée sous la voix, en
un lot :

```json
{"name": "timeline_edit", "arguments": {"op": "batch", "ops": [
  {"op": "overwrite", "track": "Vidéo", "at": "0",
   "source": {"path": "/episodes/ep12/frames/%05d.png"}},
  {"op": "overwrite", "track": "Voix", "at": "0.48",
   "source": {"path": "/episodes/ep12/pistes/voix/N1.wav"}},
  {"op": "overwrite", "track": "Voix", "at": "2",
   "source": {"path": "/episodes/ep12/pistes/voix/N2.wav"}},
  {"op": "overwrite", "track": "Voix", "at": "3.52",
   "source": {"path": "/episodes/ep12/pistes/voix/N3.wav"}},
  {"op": "overwrite", "track": "Voix", "at": "5.04",
   "source": {"path": "/episodes/ep12/pistes/voix/N4.wav"}},
  {"op": "overwrite", "track": "Musique", "at": "0", "fade_out": "1.2",
   "source": {"path": "/episodes/ep12/pistes/musique.wav"}},
  {"op": "overwrite", "track": "Bruitages", "at": "0",
   "source": {"path": "/episodes/ep12/pistes/bruitages.wav"}},
  {"op": "set_track", "track": "Musique",
   "duck": {"under_track": "Voix", "depth": 9}}
]}}
```

Le premier clip est le rendu Blender de l'épisode, ses images telles
qu'elles sortent, à la cadence de la timeline ; un fichier vidéo
(`…/pistes/image.mp4`) se pose de la même façon.

Réponse : les identifiants des sept clips, bout à bout, la durée de la
timeline et le rang de l'historique. Un refus au rang k n'écrit rien
(`batch_failed`, `details.index`) ; les fichiers déjà importés restent à
l'index.

3. Les titres et le filigrane, en un lot. Un modèle de style (`preset`,
SV-423) et un placement prêt (`placement`) évitent d'écrire couleurs,
contour, ombre, ancre et position :

```json
{"name": "text_layer_edit", "arguments": {"op": "batch", "ops": [
  {"op": "create", "track": "Titres", "content": "UN",
   "range": {"start": "1", "duration": "1.2"},
   "preset": "episode", "placement": "upper_third",
   "style": {"font_family": "Montserrat Black", "size_px": 170, "align": "center"}},
  {"op": "create", "track": "Titres", "content": "DEUX",
   "range": {"start": "3", "duration": "1"},
   "preset": "episode", "placement": "upper_third",
   "style": {"font_family": "Montserrat Black", "size_px": 120, "align": "center"}},
  {"op": "create", "track": "Titres", "content": "TROIS",
   "range": {"start": "6", "duration": "1.52"},
   "preset": "episode", "placement": "upper_third",
   "style": {"font_family": "Montserrat Black", "size_px": 120, "align": "center"}},
  {"op": "create", "track": "Filigrane", "content": "@chaine",
   "range": {"start": "0", "duration": "8"}, "anchor": "bottom_right",
   "position": {"x": "26/27", "y": "37/38"},
   "style": {"font_family": "Montserrat ExtraBold", "size_px": 40,
             "color": "#ffffffff", "align": "right",
             "outline": {"color": "#000000ff", "width_px": 3}}}
]}}
```

Le filigrane dure tout l'épisode : sur la piste des titres, il les
chevaucherait (`layer_overlap`). D'où sa piste à lui.

4. Les sous-titres incrustés, mot à mot, sans écrire de SubRip (`words`,
SV-424) :

```json
{"name": "subtitles_set", "arguments": {"language": "fr", "mode": "burn_in",
  "words": [
    {"text": "Première", "start": "0.48", "end": "0.9"},
    {"text": "réplique.", "start": "0.9", "end": "1.38"},
    {"text": "Deuxième", "start": "2", "end": "2.4"},
    {"text": "réplique.", "start": "2.4", "end": "2.9"}
  ],
  "style": {"font": "Montserrat Black", "size": 78, "margin": 575,
            "preset": "episode",
            "karaoke": {"words_per_group": 3, "accent": "#ffd400ff",
                        "scale_percent": 113, "entrance": "none",
                        "uppercase": true, "word_pop": true}}}}
```

5. La sauvegarde, `{"name": "project_save", "arguments": {}}`, puis
`project_close` si la session s'arrête là.

Avant d'exporter, un contrôle du mix (SV-450) relit le montage et mesure
son vrai son, en un appel et une réponse de quelques centaines d'octets :

```json
{"name": "timeline_inspect", "arguments": {"checks": true}}
```

```json
{"count": 2, "alerts": [
  {"code": "voice_overlap", "start": "1.88", "end": "2",
   "track_ids": ["1", "2"], "clip_ids": ["6", "7"]},
  {"code": "dialogue_gap", "start": "2.8", "end": "3.4",
   "track_ids": ["2", "1"], "clip_ids": ["7", "8"]}],
 "integrated_lufs": -14.2, "true_peak_dbtp": -6.6}
```

Les codes : `voice_overlap`, `dialogue_gap`, `music_not_ducked`
(`drop_db`), `effect_off_marker` (`offset`), `loudness` (`lufs`),
`true_peak` (`dbtp`). Les seuils se changent par `thresholds` (`gap`,
`loudness_lufs`, `loudness_tolerance_lu`, `true_peak_dbtp`,
`music_drop_db`, `effect_offset`, `effect_reach`). Le rôle d'une piste se
lit à son ducking, puis à son nom : « Voix… », « Musique… », « Bruitages… ».

**Sous un master** (`audio_edit` `master_set`, SV-475), le contrôle mesure
le mix tel que l'export le rendra, gain et limiteur posés, et ses seuils
par défaut deviennent la cible et le plafond du master : une sonie que le
master corrige ne se signale plus. Un `thresholds` écrit l'emporte.

**Avant de publier** (SV-439) : avec `network` (`tiktok`, `reels`,
`shorts`, `square_1080`), la même réponse porte `network` et `advice`,
les conseils pour ce réseau ; `keyword` et `caption` (la légende) les
accompagnent si on les connaît. Ce sont des conseils, pas des alertes :
`count` ne les compte pas.

```json
{"name": "timeline_inspect",
 "arguments": {"checks": true, "network": "tiktok", "keyword": "sinus"}}
```

```json
{"network": "tiktok", "advice": [
  {"code": "opening", "verdict": "ok", "source": "consensus",
   "note": "La voix parle dès 0,4 s", "at": "0.4", "clip_ids": ["5"]},
  {"code": "silent_text", "verdict": "review", "source": "consensus",
   "note": "La voix n'est pas sous-titrée : sans le son, la vidéo ne dit rien",
   "at": "0.4", "clip_ids": ["5"]},
  {"code": "duration", "verdict": "review", "source": "consensus",
   "note": "2,4 s, sous la plage usuelle de TikTok (15 à 60 s, sans valeur officielle)",
   "at": "0"}, …],
 "alerts": [ … ], "count": 1, …}
```

Les codes, toujours les neuf dans cet ordre : `opening`, `silent_text`,
`keyword`, `duration`, `loop` (facultatif), `safe_zone`, `watermark`,
`originality`, `ai_label`. `verdict` vaut `ok`, `review` ou `unknown` (rien
sur le projet ne permet de le dire) ; `at`, `clip_ids` et `layer_ids`
disent où aller. `source` vaut `consensus` : les constats mesurés sur les
posts (SV-436) vivent dans la fenêtre, qui les fait passer devant ; un
agent les lit dans `rapport-analyse.md`.

**D'où vient la vidéo.** `watermark` lit le nom des médias montrés et
leurs métadonnées (le premier et le dernier mébioctet du fichier, où le
conteneur range `comment`, `encoder` et `handler_name`) : le commentaire
`vid:` de `TikTok`, le gestionnaire « ISO Media file produced by Google »
de `YouTube`, les noms `CapCut`, Instagram, Snapchat. C'est une
vérification déclarative : l'image n'est pas lue, et une trace absente ne
prouve rien. `originality` compare le montage aux posts publiés depuis
Svarog que Diffusion écrit dans `publies.json`, à côté de
`prevision.json` : un post venu du projet ouvert, ou un média qui *est*
le fichier d'un post (même taille, même BLAKE3 du premier et du dernier
mébioctet), donne `review` et le clip concerné. Sans cette liste, ou
vide, `unknown` ; les posts publiés hors de Svarog ne sont pas connus.

## Ce que ça coûte

Mesuré par `cmd/svarog-mcp/tests/montage` sur l'épisode type (fixtures
lavfi), JSON compact, requêtes et réponses :

| montage | appels | octets envoyés | octets reçus | total |
|---|---:|---:|---:|---:|
| à l'ancienne | 38 | 7 230 | 46 654 | 53 884 |
| à la nouvelle | 6 | 3 486 | 1 958 | 5 444 |

Six appels avec `project_close`, cinq sans : moins d'un dixième des octets,
et quarante fois moins à lire en réponse. Les deux montages laissent la même
timeline : le test la relit des deux côtés et les compare (durée, pistes,
ducking, place et son de chaque clip, plage et texte de chaque calque). Pour
comparaison, relire ce projet coûte 14,9 ko par `timeline_inspect` et
1,8 ko par `media_list` : la recette n'en a pas besoin.

Pour rejouer la mesure :

```bash
SVAROG_REQUIRE_FFMPEG=1 cargo nextest run -p svarog-mcp-server --test montage --no-capture
```

Le montage à l'ancienne est celui du script des épisodes 3D d'avant
SV-430 : six `add_track`, un `timeline_inspect` pour relire les
identifiants, trois appels par fichier (`media_import`, `media_info`,
`overwrite`), un appel par titre, le ducking et le fondu en deux appels,
chaque instant converti en trames `n/25`.

## Les bruitages, par leur nom (SV-476)

Plus besoin de synthétiser un wav mixé : `add_sfx` pose un bruitage
séparé, que l'aimant des temps (`snap`) et `undo` connaissent.

```json
{ "op": "add_sfx", "name": "whoosh", "at": "12.4", "snap": "beat", "gain_db": -6 }
```

- Quinze noms, quatre variantes chacun, générés au premier usage
  (déterministes, aucun fichier binaire dans le dépôt) : `whoosh`,
  `swoosh`, `boom`, `impact`, `thud`, `pop`, `click`, `boing`, `sizzle`,
  `rumble`, `riser`, `downlifter`, `ding`, `glitch`, `scratch`.
  `media_list {library: "sfx"}` les liste, avec les sons ajoutés par
  l'utilisateur.
- Sans `variant`, la variante est tirée de `name` et de `at` : le même appel
  pose toujours la même.
- `snap` : `frame`, `beat`, `bar`, `drop`, comme `overwrite`.
- La piste « Bruitages » est créée au besoin, dans le même pas
  d'historique ; dans un lot, elle doit exister avant.
- `unknown_sfx` d'un nom inconnu, avec `details.available`.
- De vrais sons s'y rangent d'un appel, `media_import {sfx_library: {dir,
  name}}` (SV-489) : la réponse donne le `variant` de chacun.
- Le format du dossier, pour y ranger ses propres sons :
  [`bruitages.md`](bruitages.md).

## Livrer sans musique, et les pistes séparées (SV-484)

Les sons tendance de TikTok ne s'ajoutent que dans l'application : on livre
la vidéo sans musique, et le son se pose dans TikTok. Plus besoin de rendre
la piste muette puis de la remettre : `render_start` tait des pistes pour
ce seul rendu, sans toucher au projet.

```json
{"name": "render_start", "arguments": {"output": "/episodes/ep12/ep12.mp4",
  "preset": "tiktok", "variants": [{"name": "sans_musique", "mute": ["Musique"]}],
  "stems": true}}
```

Réponse :

```json
{"render_id": "4",
 "renders": [
   {"render_id": "4", "output": "/episodes/ep12/ep12.mp4", "variant": null},
   {"render_id": "5", "output": "/episodes/ep12/ep12.sans_musique.mp4", "variant": "sans_musique"}],
 "stems": [
   {"track_id": "2", "name": "Voix", "output": "/episodes/ep12/ep12.stem.voix.wav"},
   {"track_id": "3", "name": "Musique", "output": "/episodes/ep12/ep12.stem.musique.wav"}]}
```

- `mute` : les pistes que ce rendu tait, par nom ou par identifiant. Leur
  son quitte le mélange **et la mesure du master** : la sonie visée est
  celle de ce qui reste. Leur image reste, et ce qui baisse sous elles
  baisse encore. Le muet de la piste, dans le projet et la fenêtre, ne
  change pas.
- `variants` : un fichier de plus par variante, à côté de la sortie,
  `<sortie>.<name>.<extension>`, sous son seul `mute` (celui de l'appel ne
  s'y ajoute pas). Au plus 8 ; `name` de 1 à 40 signes parmi `a-z`, `0-9`,
  `_`, `-`. Chaque fichier est un rendu de la file, que `render_status`
  suit par son `render_id`.
- `stems: true` : un WAV flottant 32 bits par piste qu'on entend et que
  l'appel ne tait pas, `<sortie>.stem.<piste>.wav`, écrit avant le fichier
  demandé : volume, panoramique, fondus et ducking compris, sans master,
  calé sur le début de l'intervalle rendu. Additionnées, les pistes
  redonnent le mélange avant master (à −80 dB près, mesuré par
  `crates/render/tests/mixdown.rs`). Un rendu qui échoue les efface.
- Refus : `unknown_mute_track` pour un nom qu'aucune piste de son ne porte,
  ou que plusieurs portent — `details.tracks` liste les pistes avec leur
  identifiant, leur nom et leur nature ; `invalid_variant` pour un nom mal
  formé ou donné deux fois. Rien n'est mis en file.

Dans la fenêtre, la carte Son du panneau d'export : « Sans musique » coupe
d'office la musique reconnue (une piste audio qui baisse sous une autre, ou
nommée « Musique »), « Choisis les pistes à couper » ouvre la liste, et
« Pistes séparées » écrit les WAV.

## Caler le montage sur un son tendance : la piste guide (SV-485)

Le son tendance ne part pas à l'export : il se pose dans TikTok. Pour
couper et caler le drop dessus quand même, on le pose sur une piste audio
qu'on marque **guide** : elle s'entend en lecture, montre sa forme d'onde
et ses temps, et n'entre dans **aucun** rendu.

```json
{"name": "timeline_edit", "arguments": {"op": "batch", "ops": [
  {"op": "add_track", "kind": "audio", "name": "Son tendance"},
  {"op": "overwrite", "track": "Son tendance", "at": "0",
   "source": {"path": "/sons/tendance.mp3", "start": "12.4"}},
  {"op": "set_track", "track": "Son tendance", "guide": true}]}}
```

`timeline_inspect` la signale dans le résumé des pistes, avec le passage à
choisir dans l'application :

```json
{"track_id": "7", "name": "Son tendance", "kind": "audio", "guide": true,
 "guide_passage": {"at": "62/5", "at_display": "00:00:12.400", "shown": "0:12.4",
   "says": "dans TikTok, choisis le passage qui commence à 0:12.4"}}
```

- `guide` ne se pose que sur une piste audio (`wrong_track_kind` ailleurs) ;
  absent d'un `.svarog` d'avant, il vaut `false`. `timeline_undo` le défait
  sous le nom `set_track`.
- Jamais rendue : ni à l'export, ni dans une variante, ni en piste séparée
  (`stems` ne l'écrit pas), ni à la mesure du master, ni dans un rendu
  d'intervalle. Ce qui baisserait sous elle ne baisse pas. Le contrôle du
  mix et les conseils avant de publier ne la comptent pas : ce n'est pas la
  musique du mix exporté. Il n'est pas besoin de la taire par `mute`.
- Entendue en lecture : la fenêtre la mixe en direct, et le son qu'une
  lecture demande au serveur (`preview { op: "play" }`) la garde.
- `guide_passage` : l'instant du son qui tombe à 0:00 de la vidéo, celui où
  commencer le passage dans l'application pour que ses temps restent où le
  montage les a calés. C'est le début de la source du premier clip actif,
  moins ce qu'il en aurait joué avant sa place. `at: null` et une phrase
  qui le dit pour un clip guide posé plus loin que sa source n'a de son
  avant lui. Au dixième de seconde, arrondi au plus proche.
- **L'aimant** `snap: "beat" | "bar" | "drop"` vise d'office les temps des
  pistes guide quand il y en a une : on la pose pour s'y caler. Sans guide,
  il vise les pistes de musique comme avant ; `music_clip_id` choisit
  toujours un autre clip, la musique du mix par exemple.

Dans la fenêtre : le casque à gauche du panoramique d'une piste audio la
fait guide ; sa rangée prend une teinte violette et l'étiquette « Guide »,
et l'inspecteur d'un de ses clips dit « TikTok : dès 0:12.4 ».

## La couverture (SV-488)

Le même `render_start` écrit aussi la couverture : l'image de la timeline à
un instant, un titre posé dessus avec un préréglage de titre, hors de
l'interface du réseau.

```json
{"name": "render_start", "arguments": {"output": "/episodes/ep12/ep12.mp4",
  "preset": "tiktok",
  "cover": {"at": "3.5", "title": "Trois astuces de montage", "preset": "badge"}}}
```

Réponse :

```json
{"render_id": "4",
 "cover": {"output": "/episodes/ep12/ep12.cover.png", "at": "7/2",
   "at_display": "00:00:03.500", "width": 1080, "height": 1920}}
```

- Le PNG fait la taille du projet (1080 × 1920 en vertical) et s'écrit à
  côté de la sortie, `<sortie>.cover.png`, comme les variantes et les
  pistes séparées. Il s'écrit avant la mise en file : la réponse le donne
  déjà écrit, même si le rendu échoue ensuite.
- L'image est celle que donnerait `preview` à `at`, sans sous-titres ; `at`
  de la réponse est le début de l'image tenue ; la
  piste guide n'y entre pas plus qu'ailleurs.
- `preset` (par défaut `tiktok`) est l'un des huit préréglages de titre de
  `text_layer` : `tiktok`, `neon`, `classic_subtitle`, `youtube_title`,
  `minimal`, `episode`, `badge`, `pill`.
- Les zones sûres sont celles du réseau du préréglage d'export : `tiktok`
  laisse 10 % en haut, 20 % en bas et 15 % à droite ; `reels` 10/20/12 ;
  `shorts` 10/25/15 ; `square`, `youtube` et les autres, tout le cadre. Le
  titre se pose au centre de ce qui reste, avec une marge de 5 % de la
  largeur et 2,5 % de la hauteur, au quart haut ; il passe à la ligne
  (trois lignes au plus) et son corps diminue jusqu'à tenir. Il n'est
  jamais sous l'interface.
- Sans `title`, l'image seule.
- Refus : `unknown_title_preset` pour un préréglage inconnu, avec
  `details.presets` qui les liste ; `range_outside_timeline` pour un
  instant hors de la timeline ; `invalid_time` (`details.parameter:
  "cover.at"`) pour un instant illisible. Rien n'est mis en file.

Dans la fenêtre, la carte Couverture du panneau d'export : la case
« Couverture », l'instant (la tête de lecture tant qu'il n'est pas tapé),
le titre, le modèle, et un aperçu sur l'image du moniteur où l'interface du
réseau est grisée. Le fichier se montre au rendu fini.

## Un sujet qui bouge : le fichier de suivi (SV-486)

Dans un gros plan, le sous-titre ne doit pas passer sur la bouche.
Blender écrit, image par image, le cadre de chaque sujet projeté par la
caméra ; Svarog en écarte les sous-titres incrustés et les titres.

### Le format

Un fichier JSON, absolu, sous une racine du serveur, relu à chaque
appel : un suivi que Blender réécrit compte dès l'appel suivant.

```json
{"fps": 24, "width": 1080, "height": 1920, "frames": [
 {"f": 0, "boxes": [{"id": "tete_negronis", "x": 41.20, "y": 22.50, "w": 18.30, "h": 10.40}]},
 {"f": 1, "boxes": [{"id": "tete_negronis", "x": 41.35, "y": 22.48, "w": 18.31, "h": 10.42}]},
 {"f": 2, "boxes": []}]}
```

- `fps` : les images par seconde du rendu, lues au millième (`23.976`).
- `f` : le rang de l'image **depuis le début du fichier vidéo**, pas de la
  timeline. Une image absente, ou `boxes: []`, ne montre aucun sujet.
- Une boîte : `x` et `y` son coin haut gauche, `w` et `h` sa taille, en
  pour cent de l'image, origine en haut à gauche, de 0 à 100. `id` nomme
  le sujet (facultatif) ; plusieurs sujets par image.
- `width` et `height` sont admis et non relus : tout est en pour cent.
- Chaque boîte s'élargit au pour cent entier qui la contient.

### L'appel

`avoid` reçoit le fichier à côté des rectangles fixes, et `media_id` le
média dont `f` compte les images :

```json
{"name": "timeline_inspect", "arguments": {"checks": true, "network": "tiktok",
  "avoid": [{"track_file": "/episodes/ep12/suivi/plan3.json", "media_id": "7"}],
  "fix": true}}
```

Chaque clip qui montre ce média reprend ses images : sa position, son
rognage de début de source, sa vitesse et son sens. Les plans découpés
par `cuts` dans un même rendu partagent donc un seul fichier. Sans
`media_id`, l'image 0 est le début de la timeline (un suivi du montage
entier).

Sans `fix`, le contrôle dit `subtitles_over_subject` pour chaque réplique
qui couvre le sujet pendant qu'elle s'affiche (son `start` et son `end`),
et `text_over_subject` pour chaque titre. `fix` marche avec `network` ou
sans lui :

- **une hauteur par réplique**, pour toute sa durée : la plus proche de sa
  place normale qui évite toutes les boîtes de toutes les images qu'elle
  couvre. Elle ne bouge jamais en cours de réplique, ni au milieu d'un
  mot du karaoké : un groupe prend la hauteur de la réplique de son
  premier mot. Entre deux répliques, elle change d'un coup, sans glissé ;
- la place d'une réplique est mesurée sur le plan que le rendu et la
  fenêtre dessinent (SV-479) : ses lignes, la police mesurée, le contour
  et l'ombre autour ;
- avec `network`, elle reste dans la zone sûre du réseau. Si aucune place
  ne dégage le sujet, la réplique garde celle qui le couvre le moins, et
  `warnings` la nomme : `{"code": "subject_not_cleared", "start", "end",
  "message"}` ;
- les hauteurs s'écrivent sous `style.positions` de la langue incrustée
  (une par réplique déplacée ; les autres restent à `margin`), que
  `subtitles_get` relit ; chaque titre qui couvre le sujet va à sa place
  libre, par l'éditeur. `fixed` compte les textes déplacés.

Les refus : `path_outside_roots` (le fichier n'est pas ouvert),
`invalid_track_file` (illisible, pas du JSON, champ inconnu ou absent,
`fps` nul, image donnée deux fois ; `details.frame`) et
`track_out_of_bounds` (une boîte hors de 0 à 100 % ; `details.frame` et
`details.box`).

### À la main

`subtitles_set` reçoit les mêmes hauteurs sous `style.positions`, `y` le
bas du texte en pour cent de la hauteur depuis le haut :

```json
{"name": "subtitles_set", "arguments": {"language": "fr", "mode": "burn_in",
  "path": "/episodes/ep12/fr.srt",
  "style": {"font": "Liberation Sans", "size": 64, "margin": 150,
    "positions": [{"from": "12.4", "to": "15.0", "y": 45}]}}}
```

Une réplique prend la hauteur du premier passage qui contient son début ;
pour une seule réplique, un passage de son début à sa fin. Dans la
fenêtre, la carte « Réplique » de l'inspecteur a la ligne « Hauteur » :
le curseur la monte ou la descend, le champ vidé la remet à la marge. Le
rendu, l'aperçu et la lecture de la fenêtre lisent le même plan : la
réplique tombe au même endroit, à 2 pixels près.

## Un recadrage qui suit le sujet (SV-487)

Le même fichier de suivi recadre un plan : `set_clip` pose les images
clés de `transform` (`x`, `y`, `scale`) qui gardent le centre d'un sujet
dans une zone du cadre. Aucun nouvel outil (ADR 0007) : c'est le membre
`follow` de `transform`.

```json
{"name": "timeline_edit", "arguments": {"op": "set_clip", "clip_id": "42",
  "transform": {"follow": {"track_file": "/episodes/ep12/suivi/plan3.json",
    "id": "tete_negronis", "zone": {"x": 40, "y": 25, "w": 20, "h": 15},
    "zoom": 120, "smoothing": "1/3"}}}}
```

- `track_file` : le fichier de SV-486, sous une racine, relu à chaque
  appel. `f` compte les images du média du clip ; le clip les reprend
  avec son rognage, sa vitesse et son sens.
- `media_id` : facultatif, le média du clip par défaut ; un autre est
  refusé.
- `id` : le sujet suivi ; sans lui, la première boîte de chaque image.
  Une image sans le sujet est comblée en ligne droite entre ses
  voisines ; avant la première et après la dernière, le cadre tient.
- `zone` : où garder le centre du sujet, en % du cadre depuis le coin
  haut gauche ; par défaut le carré de 10 % au centre
  (`{x: 45, y: 45, w: 10, h: 10}`). Le cadre vise le centre de la zone.
- `zoom` : en centièmes de l'échelle qui couvre tout le cadre, de 100
  (par défaut) à 400. À 100, une source 16:9 dans un cadre 9:16 a toute
  sa largeur pour suivre, mais une source déjà verticale n'a aucune marge
  : il faut zoomer pour que le cadre puisse bouger.
- `smoothing` : l'écart type du lissage, en temps, `"1/3"` par défaut,
  `"0"` pour suivre image par image, 5 s au plus.

**Le lissage** est un filtre gaussien centré : une moyenne à poids
positifs des images voisines, donc **sans dépassement** (le cadre ne va
jamais au-delà du sujet pour revenir) et sans retard (un mouvement à
vitesse constante passe tel quel). Le résultat est ensuite ramené dans
la bande où le sujet reste dans la zone : le lissage efface ce qui
tremble, il ne fait jamais sortir le sujet. Enfin, le décalage reste dans
la portée **sans bord noir**, à 2 pixels près des arrondis du rendu ;
quand garder le sujet dans la zone montrerait le noir (un sujet collé au
bord de l'image), le bord gagne et la réponse le dit.

Les images clés sont aussi rares que possible : une ligne droite tant que
la valeur lue reste à 2 pixels du cadrage voulu et dans la portée, à
chaque trame. Tout s'écrit en un pas : un `timeline_undo` le défait.

### Le punch-in

Un zoom vers le sujet le temps d'une réplique des sous-titres, en un
appel :

```json
{"transform": {"follow": {"track_file": "/episodes/ep12/suivi/plan3.json",
  "punch_in": {"cue": 4, "zoom": 130, "ease": "1/4", "language": "fr"}}}}
```

- `cue` : le numéro de la réplique, depuis 1 comme dans le `SubRip`.
- `zoom` : l'agrandissement pendant la réplique, en centièmes du cadrage
  suivi, de 101 à 400 (130 par défaut).
- `ease` : la durée de l'entrée et de la sortie, adoucies en courbe en S
  (`"1/4"` par défaut), ramenée à la moitié de la réplique au plus, une
  trame au moins. L'entrée commence au début de la réplique, la sortie
  finit à sa fin.
- `language` : la première langue de sous-titres du projet par défaut.

Le cadre suit le sujet pendant tout le clip, sous l'échelle de chaque
trame.

### La réponse

```json
{"followed": [{"clip_id": "42", "scale": 412,
  "keys": {"x": 9, "y": 1, "scale": 0},
  "outside_zone": [{"start": "1.48", "end": "1.72"}]}]}
```

`scale` : l'échelle la plus forte posée ; `keys` : le nombre d'images
clés de chaque membre (0 pour une valeur fixe) ; `outside_zone` : les
intervalles de la timeline où le centre du sujet sort de la zone parce
que le bord noir l'emporte, vide d'ordinaire. Dans un lot, le clip est lu
tel qu'il est avant le lot.

Les refus : `path_outside_roots` (avant toute lecture),
`invalid_track_file`, `track_out_of_bounds` (`details.parameter` vaut
`transform.follow.track_file`), `no_tracked_subject` (aucune image que
le clip montre n'a ce sujet ; `details.id`), `unknown_subtitles` (un
punch-in sans sous-titres), `exclusive_params` (`follow` avec `x`, `y`
ou `scale`), `invalid_params` (une zone hors du cadre, un autre média, un
clip sans image, une réplique absente ou hors du clip, une échelle
au-delà de 1000).

## Fondre un plan dans ce qu'il recouvre (SV-521)

Un clip d'une piste vidéo supérieure se mêle à ce qui est dessous selon
son mode de fusion, le membre `blend` de `transform`, sans outil de plus :

```json
{"op": "set_clip", "clip_id": "42", "transform": {"blend": "screen", "opacity": 70}}
```

Les modes : `normal` (par défaut, qui ne s'écrit pas au fichier),
`multiply`, `overlay`, `screen`, `lighten`, `darken`, `difference`,
`soft_light`. L'opacité dose le mélange entre le dessous et le résultat
du mode ; le recadrage et les coins tournés laissent le dessous intact.
Sur la piste vidéo du fond, il n'y a rien à quoi se mêler : le mode ne
fait rien. `timeline_inspect` rend `blend` dans `transform` quand il
n'est pas normal. Le rendu, l'aperçu et la lecture de la fenêtre passent
par le même graphe ffmpeg : ce que la fenêtre montre est ce que l'export
écrit. Dans la fenêtre, c'est le menu « Fusion » de la carte
Transformation.

## Les effets d'une extension (SV-510)

Une extension active peut apporter des effets d'image et de son, décrits
dans son manifeste. `set_clip` les pose sous `extension_effects`, la liste
entière dans son ordre d'application, chaque effet nommé par son extension
et son identifiant, ses valeurs typées :

```json
{"name": "timeline_edit", "arguments": {"op": "set_clip", "clip_id": "7",
 "extension_effects": [{"extension": "retro", "effect": "grain", "values": {"amount": 40}}]}}
```

Le serveur les juge contre les manifestes qu'il a lus à son démarrage ; un
effet dont l'extension manque ensuite reste dans le projet et le rendu
l'ignore. Le détail : [`docs/extensions/effets.md`](../extensions/effets.md).

## Stabiliser un clip filmé à la main (SV-522)

`set_clip` règle la stabilisation d'un clip vidéo sous `stabilization` ;
chaque membre absent garde sa valeur :

```json
{"name": "timeline_edit", "arguments": {"op": "set_clip", "clip_id": "7",
 "stabilization": {"enabled": true, "shakiness": 7, "smoothing": 20,
                   "edges": "black", "zoom": true}}}
```

- `shakiness` (1 à 10) est la force de l'analyse : la changer la relance.
  `smoothing` (1 à 60 trames de part et d'autre), `edges` (`black` ou
  `keep`, l'image précédente) et `zoom` ne se lisent qu'au rendu.
- L'analyse (`vidstabdetect`) tourne en arrière-plan, une par média et par
  force, deux à la fois ; son fichier reste dans le cache du projet
  (`<projet>.svarog.d/stabilize/`), sous une clé qui hache l'empreinte du
  média et la force. `media_list` dit où elle en est, sur la ligne du
  média : `"stabilization": [{"shakiness": 7, "state": "analyzing",
  "progress": 0.42}]`, l'état étant `waiting`, `analyzing`, `ready`,
  `cancelled`, `failed` ou `unavailable` (avec `reason`).
- `{"stabilization": {"cancel": true}}`, seul, arrête l'analyse du média
  du clip sans rien écrire ; un réglage la relance.
- Tant que l'analyse n'est pas prête, la lecture et l'aperçu montrent le
  clip tel quel ; `render_start` refuse par `stabilization_pending`
  (`details.clip_ids`). Sur un ffmpeg sans libvidstab, l'analyse se dit
  `unavailable` et l'export refuse par `stabilization_unavailable` :
  `deshake`, mesuré pire que le clip non stabilisé sur la mire d'épreuve,
  n'est pas un repli.

## Faire de plusieurs clips un seul bloc (SV-525)

`nest` fait des clips nommés, sur une ou plusieurs pistes, un seul bloc :

```json
{"name": "timeline_edit", "arguments": {"op": "nest", "clip_ids": ["4", "9", "12"]}}
```

- Le bloc est un clip comme un autre, posé sur la plus basse des pistes
  vidéo choisies, au début du premier clip : il se déplace, se coupe, se
  rogne et se règle (opacité, transformation, mode de fusion, fondus)
  par les opérations ordinaires. Son identifiant revient dans
  `created_clip_ids` ; un seul pas d'historique (`undone: ["nest"]`).
- Refusé : une sélection vide (`nest_empty`), sans clip vidéo
  (`nest_no_picture`), qui coupe un groupe de liens (`nest_splits_link`),
  un clip dont une coupe porte un fondu (`nest_transition`), une piste de
  calques (`nest_wrong_kind`), un clip resté sur la place du bloc
  (`overlap`). Un groupe de liens entièrement choisi se dissout.
- Son contenu est un média du projet : `media_list` le montre sous son
  nom (`file_name: "Bloc 1"`) avec `"nested": {"name": "Bloc 1", "state":
  "rendering", "progress": 0.4}`, l'état étant `waiting`, `rendering`,
  `ready` ou `failed` (avec `reason`). Il est pré-rendu sans perte, en
  arrière-plan, par la file des rendus (`render_list` le montre), dans
  `<projet>.svarog.d/nested/`, sous une clé qui hache le contenu, les
  réglages de la timeline et l'empreinte de chaque média cité.
  `render_start` refuse par `nest_pending` (`details.media_ids`) tant
  qu'il n'est pas prêt.
- `unnest` rend aux pistes d'origine ce que le bloc montre, coupé à ses
  bornes, sous des identifiants neufs : `{"op": "unnest", "clip_id":
  "31"}`. Les réglages du bloc lui-même sont perdus ; un bloc accéléré,
  ralenti, inversé ou figé est refusé (`nest_retimed`).
- Ni l'un ni l'autre ne se joue dans un lot (`nest_in_batch`).

### Éditer le contenu d'un bloc (SV-526)

Le contenu se lit et s'écrit sans désimbriquer, par le `media_id` du bloc
(la ligne `nested` de `media_list`) :

```json
{"name": "timeline_inspect", "arguments": {"block": "17"}}
{"name": "timeline_edit", "arguments": {"op": "batch", "block": "17",
  "ops": [{"op": "split", "track": "V2", "at": "2/5"}]}}
```

- `timeline_inspect {block}` rend les pistes et les clips du bloc, depuis
  zéro, sous le rang d'historique du projet.
- `timeline_edit` `batch {block, ops}` joue ses opérations sur ce contenu,
  tout ou rien, en **un pas de l'historique du projet** : `timeline_undo`
  le défait sous le nom `batch`, entre les gestes du montage. Les clips
  posés dans un bloc prennent des identifiants jamais servis dans le
  projet.
- Le bloc garde son identifiant et son nom ; sa clé change, il se
  pré-rend de nouveau (`nested.state` repasse par `rendering`) et sert
  l'ancien fichier jusqu'au neuf. Défaire adopte aussitôt le fichier de
  l'ancien contenu s'il est encore dans le cache.
- Refusé : un média qui n'est pas un bloc (`command`, source
  `not_a_block`) ; un contenu laissé vide (`nest_empty`), ou qui porterait
  une transition (`nest_transition`) ou un calque (`nest_wrong_kind`).
- `preview {block}` (SV-551) montre ce contenu : `frame` sa trame composée
  à l'instant `at` du bloc, `play` ses morceaux sur sa durée à lui. C'est
  le contenu qui se compose, pas le pré-rendu : l'image suit un geste
  fait dans le bloc sans attendre le fichier de `nested/`. La réponse de
  `frame` dit `block`. Refusé avec `media_id` ou `subtitle_language`
  (`exclusive_params`), et sur un média qui n'est pas un bloc
  (`not_a_block`).

```json
{"name": "preview", "arguments": {"op": "frame", "at": "1/2", "block": "17"}}
```

## Ce qu'il ne faut plus faire

- Rendre une piste muette avant l'export, puis la remettre : `mute` le
  fait pour le seul rendu, et une piste guide ne part jamais au rendu.
- Relire `timeline_inspect` après chaque écriture : la réponse d'une
  écriture dit déjà ce qui a été créé, la durée et le rang de l'historique.
- Calculer `int(durée × cadence)` pour poser un média entier.
- Écrire `round(t × 25)/25` : `"1.48"` dit la même chose, exactement.
