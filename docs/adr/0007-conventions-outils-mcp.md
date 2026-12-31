# ADR 0007 — Conventions des outils MCP
statut: accepté
date: 2026-09-17
remplace: —
ticket: SV-139

## Contexte

Le serveur MCP est l'interface primaire de Svarog (`docs/INGENIERIE.md`
§ 1) : l'agent est l'opérateur, et il ne voit du moteur que ce que les
outils lui montrent. SV-138 a livré le serveur `rmcp` 3.3.0 avec zéro
outil ; le jalon M7 en ajoute jusqu'à trente (§ 2.6, § 8, SV-141 à
SV-155), écrits par des tickets différents. Ce qu'ils partagent se décide
avant le premier.

Les règles du document d'ingénierie en jeu :

- § 2.6 : trente outils au plus, composés (`timeline_edit` avec une
  opération en paramètre) ; un outil valide ses entrées à la frontière et
  appelle un service ; « les erreurs métier sont renvoyées comme résultats
  d'outil structurés (`is_error: true`, code stable, message court), jamais
  comme erreurs de protocole. L'agent doit pouvoir réagir » ; l'état du
  projet est une ressource, pas une réponse d'outil.
- § 2.3 et ADR 0003 : le temps est un rationnel exact, `f64` n'apparaît
  qu'à l'affichage ; « la forme textuelle admise aux frontières (outils
  MCP, CLI) relève de l'ADR des conventions MCP ; ce ne sera jamais un
  décimal ».
- § 3.5 : les schémas JSON des outils sont sous instantané `insta`.
- § 7 : toute entrée externe est validée à la frontière, un chemin hors
  racine est refusé avant tout accès disque, aucun secret ni chemin absolu
  ne sort.

Ce que les domaines écrivent déjà, et que les outils ne redéfinissent pas :

- `timeline` sérialise le temps en `"num/den"` dans sa base, non réduit
  (SV-040), une couleur en `"#rrggbbaa"`, et lit ces formes par les mêmes
  règles ; `Display` d'un `Timecode` donne `HH:MM:SS.mmm`, calculé en
  entiers, tronqué vers zéro, signe conservé, heures sur deux chiffres au
  moins (SV-023).
- Un identifiant du domaine est un `u64` sous un type distinct (`ClipId`,
  `TrackId`, `MediaId`, `LayerId`, `MarkerId`, `RegionId`, `LinkGroupId`),
  tiré d'un seul compteur pour les sept familles : une valeur ne désigne
  qu'une entité, toutes familles confondues (SV-025). Le fichier projet
  l'écrit comme l'entier nu (ADR 0005).
- `timeline::Error` a quarante-quatre variantes, une par règle violée,
  sous-enums `LinkError`, `ParseError` et `HistoryError` compris (SV-043) ;
  chaque message est en français, sans point final, et nomme les
  identifiants que la variante porte. Les autres domaines (`media`,
  `render`, `speech`, `project`) ont chacun leur `Error` de la même forme.

Ce que `rmcp` 3.3.0 offre : `CallToolResult::structured_error(value)`
écrit la valeur en `structured_content`, la répète en bloc texte et pose
`is_error: true` ; `ErrorData` porte une erreur JSON-RPC (`-32601` méthode
inconnue, `-32602` paramètres invalides, `-32603` erreur interne) ;
chaque requête reçoit un `CancellationToken` annulé par
`notifications/cancelled` ; un `progressToken` du client permet
`notifications/progress`. Le protocole 2026-07-28 ajoute des tâches
asynchrones (`resultType: "task"`, SEP-2663).

Ce que son routeur d'outils décide seul, lu dans sa source
(`handler/server/router/tool.rs`, `ToolRouter::call`) : un outil inconnu
ou désactivé est refusé par `-32602` (« tool not found »), pas par
`-32601` ; des paramètres qui ne se désérialisent pas — champ obligatoire
absent, type JSON faux, membre d'énumération inconnu, champ inconnu quand
la structure porte `deny_unknown_fields` — ne font pas une erreur
JSON-RPC mais un résultat d'outil `is_error: true` à un seul bloc texte,
`failed to deserialize parameters: …`, sans `structured_content` ni code
(depuis `rmcp` 1.8.0, #894).

Deux contraintes de plus, propres à l'agent :

- Un client MCP est souvent écrit en JavaScript (l'inspector, les
  clients de bureau) : un entier au-delà de 2^53 y perd sa précision.
- Chaque octet d'une réponse coûte des tokens à chaque appel, et l'agent
  réagit à des codes, pas à des phrases (SV-163).

## Décision

### Nommage : `domaine_action`

Un outil se nomme `domaine_action`, en `snake_case` ASCII : d'abord le
domaine que l'agent manipule, puis ce qu'il en fait — un verbe à
l'impératif (`import`, `edit`, `start`, `cancel`, `run`, `approve`) ou le
nom de ce qui est rendu (`info`, `list`, `status`). `frame` et `sheet` ne
sont pas de cette liste : la table ci-dessous en fait deux **valeurs d'`op`**
de l'outil `preview`, non deux actions suffixées.

Un domaine publié **en un seul outil composé** porte le nom du domaine
seul : `preview`, `otio`. L'action y est le discriminant `op`, et lui
accoler un second mot ferait croire à l'agent qu'un `preview_autre_chose`
existe ailleurs. `generate` (ADR 0014) est de cette forme, son domaine
étant le verbe.

Les domaines sont une liste fermée : `project`, `media`, `timeline`,
`text_layer`, `audio`, `subtitles`, `speech`, `preview`, `render`, `otio`,
`localize`, `plan`, `generate`. Un domaine s'ajoute par le ticket qui
apporte son premier outil, et ce ticket met la liste à jour dans
`docs/mcp/outils.md` (SV-160). Un outil qui ne rentre dans aucun domaine
n'est pas un outil, c'est une opération d'un outil composé.

#### Le catalogue, arrêté à trente noms

Le budget de § 2.6 est de trente. Le catalogue de § 8 en nommait
trente-deux, et l'ADR 0014 y ajoute `plan_edit` et `generate` :
trente-quatre pour trente places. SV-159 tranche ici, et le catalogue
ci-dessous **est** le contrat — un trente-et-unième nom demande un
amendement de ce paragraphe, pas une PR d'outil.

| Domaine | Noms | |
|---|---|---|
| `project` | `project_new`, `project_open`, `project_save`, `project_close` | 4 |
| `media` | `media_import`, `media_list`, `media_info`, **`media_analyze`** | 4 |
| `timeline` | `timeline_inspect`, `timeline_edit`, `timeline_undo`, `timeline_redo` | 4 |
| `text_layer` | `text_layer_edit` | 1 |
| `audio` | `audio_edit` | 1 |
| `subtitles` | `subtitles_set`, `subtitles_get` | 2 |
| `speech` | `speech_transcribe`, `speech_synthesize`, `speech_voices`, `speech_fit` | 4 |
| `preview` | **`preview`** | 1 |
| `render` | `render_start`, `render_status`, `render_cancel` | 3 |
| `otio` | **`otio`** | 1 |
| `localize` | `localize_run`, `localize_status`, `localize_approve` | 3 |
| `plan` | `plan_edit` | 1 |
| `generate` | `generate` | 1 |

Les quatre places viennent de trois fusions, et de trois seulement :

- **`media_analyze`** absorbe `media_waveform`, `media_silences` et
  `media_scenes` (`op: "waveform" | "silences" | "scenes"`) — deux places.
- **`preview`** absorbe `preview_frame` et `preview_sheet`
  (`op: "frame" | "sheet"`) — une place.
- **`otio`** absorbe `otio_export` et `otio_import`
  (`op: "export" | "import"`) — une place.

#### La règle qui dit ce qui se compose

La mesure du paragraphe suivant retire à la fusion tout argument
d'économie : elle ne rend pas d'octets, elle en coûte. Ce qu'elle change
est la **surface de choix**, et la règle se lit donc sur le raisonnement
de l'agent, jamais sur la balance :

> Deux opérations se fusionnent quand l'agent les **départage au même
> instant de son raisonnement** — il sait déjà ce qu'il veut, il choisit
> comment. Elles restent séparées quand il les appelle à des **moments
> différents** de sa boucle.

Une règle plus ancienne disait « quand ses op partagent leurs
paramètres ». Elle est écartée parce qu'elle ne sélectionne pas ce qu'elle
prétend : `media_analyze` ne partage que `media_id` — ses trois op prennent
`{ range, buckets? }`, `{ threshold_db?, min_duration? }` et
`{ threshold? }`, ce que les étapes de SV-151 disent elles-mêmes —, et les
deux op de `preview` ont des paramètres disjoints. Le partage de
paramètres décrit ce qu'une fusion **coûte** (voir « Ce que la fusion ne
rapporte pas »), pas ce qu'elle doit être.

Les trois fusions retenues, sous la règle de sélection :

- **`media_analyze`** : l'agent tient un média et choisit **quoi lui
  demander** — sa forme d'onde, ses silences, ses plans. Un seul instant,
  trois réponses.
- **`preview`** : l'agent veut voir, et choisit **combien regarder** — une
  image à un instant, ou une planche sur un intervalle.
- **`otio`** : l'agent choisit **un sens**, et rien d'autre.

Ne se fusionnent pas, et la raison est nommée :

- `render_start` / `render_status` / `render_cancel` et
  `localize_run` / `localize_status` / `localize_approve` : le triplet
  lancer/état/arrêter (« Annulation et opérations longues ») est une
  forme que l'agent doit voir. Trois noms à trois moments différents ne
  font pas une question mais trois, et un `op` les cacherait derrière une.
- `project_*` : quatre moments d'un cycle de vie, dont l'ordre est la
  seule chose que l'agent ait à apprendre du domaine.
- `subtitles_set` / `subtitles_get` : on écrit, puis on relit **plus
  tard**. Deux moments, et la fusion est de surcroît mesurée négative
  (elle coûte 29 octets).
- `timeline_undo` / `timeline_redo` : les faire entrer dans
  `timeline_edit` casserait ce que cet outil promet — que chaque appel
  soit une étape d'historique (« Idempotence »). Défaire n'en est pas
  une, c'est un déplacement dans l'historique. Ce refus ne coûte rien :
  un `timeline_history { op: "undo" | "redo" }` est mesuré à **64 octets
  de plus**, prose du tronc laissée nulle.

#### Ce que la fusion ne rapporte pas : le poids

**Tout chiffre de ce paragraphe sort de `scripts/poids-outils.mjs`**, et
`node scripts/poids-outils.mjs` les réimprime tous. Un nombre qu'aucun
script du dépôt ne redonne périme au premier instantané qui bouge : c'est
pourquoi la mesure est versée avec le texte qu'elle porte.

**La méthode.** Les instantanés `tools/list` des branches sont sérialisés
en JSON compact, **clés d'objet triées**, et comptés en octets UTF-8. Le
tri ne déplace aucun octet du publié — le script le vérifie avant tout
autre chiffre — mais il rend le comptage indépendant de l'ordre dans
lequel le modèle de fusion construit ses objets. La **contribution** d'une
liste d'outils au catalogue compte ses virgules de séparation, de sorte
que les colonnes « séparés » et « fusionné » des tables ci-dessous se
comptent de la même façon : sans cela, un tableau nu et un objet nu
diffèrent de deux octets par famille, et l'asymétrie crédite la fusion.

**Deux contrôles avant tout chiffre.** D'abord la méthode reproduit à
l'octet les quatre nombres que SV-264 a consignés : `5658a93~1` rend
21 577 octets de catalogue et 8 908 pour `timeline_edit`, `8e70d68` rend
24 197 et 11 528. Ensuite le **modèle de fusion** est validé par
reconstruction sur les trois branches : éclater les quatorze op de
`timeline_edit` en quatorze outils séparés, chacun n'emportant que les
`$defs` que sa branche référence, puis les refusionner, rend **11 528 /
12 381 / 11 528 octets — l'écart est nul sur les trois**, et l'objet
reconstruit est identique au publié, clé pour clé. Sans ce contrôle, un
modèle de fusion mesure sa propre approximation.

Catalogues publiés, mesurés :

| Branche | Noms | Octets | `timeline_edit` |
|---|---|---|---|
| `main` à `e883c38` | 14 | 24 197 | 11 528 |
| `feat/SV-284-duree-de-fondu` | 14 | 25 050 | 12 381 |
| `feat/SV-147-sous-titres` | 16 | 28 804 | 11 528 |

`main` est lu à `e883c38`, la base de la pile de SV-266, et non à sa
pointe : la fusion de cette pile y publie le `timeline_edit` de
`feat/SV-284-duree-de-fondu`, et la première rangée deviendrait la
deuxième.

**Les familles réelles, fusionnées.** Sur les seize outils de
`feat/SV-147-sous-titres`, discriminant `op` ajouté, `$defs` dédupliqués,
prose du tronc laissée **nulle** — donc au plus favorable à la fusion.
L'outil fusionné et ses op sont nommés : une fusion sans nom d'op n'est
pas mesurable, les noms d'op entrant dans chaque branche.

| Famille fusionnée | | Séparés | Fusionné | |
|---|---|---|---|---|
| `project { op: new \| open \| save \| close }` | 4 → 1 | 2 790 | 2 773 | rend 17 |
| `render { op: start \| status \| cancel }` | 3 → 1 | 4 437 | 4 431 | rend 6 |
| `media { op: import \| list \| info }` | 3 → 1 | 1 908 | 1 904 | rend 4 |
| `subtitles { op: set \| get }` | 2 → 1 | 3 995 | 4 024 | **coûte 29** |
| `timeline_history { op: undo \| redo }` | 2 → 1 | 2 328 | 2 392 | **coûte 64** |

Et le **catalogue publié de `feat/SV-147-sous-titres`**, ses seize noms
ramenés à sept par ces cinq fusions — ce n'est pas le catalogue cible,
dont quatre de ces cinq familles sont justement celles que l'arbitrage
ci-dessus refuse de fusionner :

| Forme | Noms | Octets | Écart |
|---|---|---|---|
| A — publié tel quel | 16 | 28 804 | — |
| B — cinq familles fusionnées, prose nulle | 7 | 28 870 | **+66** |
| C — idem, prose à la densité mesurée | 7 | 29 467 | **+663 (+2,3 %)** |

La prose du tronc n'est pas une hypothèse. Le **tronc** de `timeline_edit`
— l'outil sans ses branches ni ses `$defs` — est mesuré à 675 octets pour
douze op, 750 pour quatorze, et **1 068** sur `feat/SV-284-duree-de-fondu`,
à quatorze op toujours. Sa description seule y passe de 598 à **916
octets**, soit **+318 sans une seule op de plus**. L'outil entier, lui,
grossit de 853 octets : les 535 restants sont **dans les branches `oneOf`**,
de la prose par op. Un tronc est de la prose, et il grossit avec ce qu'il
doit départager ; la colonne C le facture à la densité mesurée sur le
`timeline_edit` de `feat/SV-147-sous-titres` (**42,7 octets de prose par
op**). Celui de `feat/SV-284-duree-de-fondu`, que `main` publie après la
pile de SV-266, en porte 65,4 : facturée à cette densité, la colonne C ne
serait que plus lourde.

La figer à zéro est ce qui fait apparaître un gain **famille par famille** :
`project`, `render` et `media` rendent alors 17, 6 et 4 octets. Sur
l'agrégat, même à zéro, la fusion **coûte** — la rangée B est à +66.

**Où la fusion paie réellement.** Elle rend des octets en proportion des
`$defs` que ses branches partagent, et de rien d'autre. Mesuré sur des
sous-ensembles réels de `timeline_edit` (`main` à `e883c38`), les op
éclatées en outils nommés `timeline_<op>`, prose du tronc nulle :

| Sous-ensemble | `$defs` partagés | Fusion |
|---|---|---|
| les 14 variantes | 2 526 o | rend 2 059 o / 13 places = **158 / place** |
| les 7 **avec** `$ref` | 2 526 o | rend 1 572 o / 6 places = **262 / place** |
| les 7 **sans** `$ref` | 2 o | rend 346 o / 6 places = **58 / place** |
| `insert` + `overwrite` (partagent `SourceParams`) | 623 o | rend **628 o pour 1 place** |
| `move` + `slip` (ne partagent rien) | 2 o | **coûte 11 o** |

Les trois fusions retenues ne partagent aucun `$defs`. Aucune des trois
n'est livrée : ce qu'on en mesure est un **analogue**, et sa règle de
construction est la seule chose qui rende le chiffre reproductible —
chaque op est le schéma **et** la description d'un outil (ou d'une op)
réellement publié sur `feat/SV-147-sous-titres`, copiés verbatim, seul le
nom changeant. Les sources sont choisies sur la forme des paramètres que
les étapes du backlog donnent à chaque op, et elles sont nommées :

| Fusion | Sources | Séparés | Fusionné | Prose nulle | Prose à la densité |
|---|---|---|---|---|---|
| `otio` 2 → 1 | `media_import`, `project_open` (un `path` seul) | 1 398 | 1 430 | coûte 32 | coûte 117 |
| `preview` 2 → 1 | op `split` et op `extract` de `timeline_edit` (paramètres disjoints) | 1 416 | 1 461 | coûte 45 | coûte 130 |
| `media_analyze` 3 → 1 | op `lift`, `remove_track`, `split` de `timeline_edit` (ne partagent que `track_id`) | 1 841 | 1 851 | coûte 10 | coûte 138 |

Un chiffre d'analogue dépend de ce choix de sources : ce qui est robuste
est le **signe** et l'ordre de grandeur, pas l'unité.

**Ce qu'il faut en conclure.** Le budget de trente n'est **pas** un budget
d'octets. Les trois fusions réellement retenues coûtent ensemble **+87
octets** prose nulle, **+385** prose à la densité — soit 1,3 % d'un
catalogue de 28 804 octets, et 0,3 % si l'on ne compte que les branches.
Fusionner plus largement pour tenir la lettre du plafond **alourdit** le
catalogue publié, de +66 à +663 octets sur les cinq familles réelles.
Aucune des trois fusions n'est donc retenue sur la balance : elles le sont
sur ce que l'agent départage, et elles se paient.

Le poids n'est d'ailleurs pas là où un compte de noms le chercherait. Sur
les seize outils publiés, **en octets de transport** — nom de clé,
guillemets, échappements et virgule compris, la seule convention sous
laquelle « on le retirerait » ait un sens : les **descriptions pèsent
19 690 octets, 68,4 %** du catalogue ; la clé `"$schema"` et son URL,
recopiées seize fois, en pèsent **912, soit 3,2 %**, qu'on retirerait sans
perdre un seul nom ; les noms d'outils eux-mêmes en pèsent **359, soit
1,2 %**. En valeurs brutes, hors clé et hors échappement, les mêmes trois
parts font 17 280 (60,0 %), 704 (2,4 %) et 199 (0,7 %) : le rapport entre
la prose et les noms reste de cinquante à quatre-vingt-dix pour un sous
l'une comme sous l'autre. Qui voudrait des octets les prendrait là, et ce
n'est pas le travail de ce paragraphe.

#### Ce qu'un discriminant coûte à la lecture

`tools/list` rend tout le catalogue à chaque session : l'agent lit les
mêmes octets dans les deux formes, et la fusion ne lui épargne aucune
lecture. Ce qu'elle change est la **sélection**. Un nom est un index en
un coup ; une op est un index en deux, et le second se lit dans un
`oneOf` où chaque branche a ses propres `required` et ses `$ref` vers
`$defs`. Un client qui aplatit les schémas montre alors une union, non
une signature. `timeline_edit` en est la démonstration : quatorze op,
12 381 octets sur `feat/SV-284-duree-de-fondu`, et un tronc mesuré à
1 068 octets pour dire ce que quatorze noms auraient dit seuls. C'est le prix,
et il n'est payable que pour des branches qui partagent leurs paramètres
— alors l'union est une signature plus un discriminant.

#### La soupape, quand un trente-et-unième nom se présente

Une lecture **consultée** peut devenir une ressource ; une lecture
**relue** ne le peut pas. La spécification 2025-06-18, § Resources, fait
de la sélection par le modèle une option d'hôte sur trois et ne mandate
aucun modèle d'interaction : mettre derrière une ressource ce dont
l'agent a besoin au milieu d'une boucle — `timeline_inspect`,
`media_info`, que l'agent relit pour connaître une durée avant de poser
un clip — parierait sur l'hôte. Un catalogue que l'agent consulte une
fois par session n'a pas ce défaut : celui des gabarits de l'ADR 0014 est
déjà une ressource, et **`speech_voices` est la première démotion
désignée** si une place manque. Elle n'est pas prise ici : elle dépend de
SV-156, qui pose la première ressource, et le serveur n'annonce
aujourd'hui que `enable_tools()`.

### Paramètres et réponses

- Les paramètres et les champs de réponse sont en `snake_case` ASCII. Une
  énumération s'écrit en chaîne `snake_case` (`op: "ripple_delete"`,
  `size: "small"`, `mode: "burn_in"`), jamais en entier.
- Le schéma de chaque outil est généré depuis une structure Rust
  (`schemars`, SV-140), avec `deny_unknown_fields` : un champ inconnu est
  refusé, pas ignoré. Chaque champ porte une description.
- Un paramètre facultatif a une valeur par défaut nommée dans sa
  description ; l'absence et `null` valent la même chose.
- La réponse est un objet JSON en `structured_content`, répété tel quel
  en bloc texte pour un client qui ne lit que le texte
  (`CallToolResult::structured`). Une image est un bloc image à côté,
  WebP ou PNG, jamais du base64 dans l'objet.
- Un chemin se donne tel quel, en chaîne, dans la forme de l'OS du
  serveur ; il est validé contre les racines autorisées (SV-164) avant
  tout accès. Un chemin rendu est relatif à la racine qui le contient.
  Une **sortie** (`preview` `output`, `render_start` `output`) est admise
  aussi sous le dossier temporaire du système, après la même résolution ;
  ce dossier ne s'ouvre jamais en lecture (SV-491).

### Temps

Un instant ou une durée s'écrit **en chaîne**, dans l'une des deux formes
que le domaine sait déjà produire, et dans aucune autre :

- `"num/den"` : deux entiers en écriture canonique, `den > 0`, `num`
  signé — ce que `timeline` sérialise, lu par les mêmes règles ;
- `"HH:MM:SS.mmm"` : la forme de `Display`, signe `-` facultatif devant,
  heures sur deux chiffres au moins, minutes et secondes sur deux,
  millièmes sur trois. Elle se lit comme le rationnel exact
  `millièmes/1000`, sans flottant ; c'est le domaine qui dit ensuite si
  la valeur tombe juste dans la base de la timeline (`precision`), jamais
  un arrondi silencieux.

Toute autre écriture — un décimal (`"2.5"`), un compteur de trames
(`"00:00:02:12"`), des secondes nues (`"2"`) — est refusée par le code
`invalid_time` ; un nombre JSON est hors schéma, refusé par
`invalid_params` avant que l'outil ne tourne (« Erreurs »).

En sortie, un champ de temps `x` s'écrit **deux fois** : `x` en
`"num/den"` tel que le domaine l'écrit, et `x_display` en
`"HH:MM:SS.mmm"`. L'agent recopie `x` d'une réponse dans un paramètre sans
conversion ; il lit `x_display` pour raisonner. Un champ `*_display`
n'est jamais accepté en entrée.

Un intervalle s'écrit comme le domaine l'écrit : `{ "start", "duration" }`
en entrée ; la réponse ajoute `end`, calculé, avec son `_display`.

Une vitesse, une proportion, une cadence s'écrivent `"num/den"` seulement.

Une durée mesurée sur l'horloge du poste — un `std::time::Duration`, que
ni `Timecode` ni `Ratio` ne portent — s'écrit **comme un temps, arrondie
au millième** : la paire `x` / `x_display` ci-dessus, et pas une troisième
grammaire. Le millième est la résolution que `HH:MM:SS.mmm` sait déjà
dire ; au-delà, l'écriture en clair mentirait sur la précision.

### Progression

Une opération longue rapporte son avancement par la notification
`notifications/progress` du protocole, adressée au `progressToken` que le
client a mis dans le `_meta` de sa requête — **dans cette requête, avant sa
réponse**. Un jeton ne vaut que pour une requête vivante : une tâche de
fond qui notifierait après le retour de l'appel s'adresserait à une requête
close, que le client jette, et que le transport HTTP perd par
construction. Sans jeton, rien n'est émis ; on n'en invente pas un. Ce qui
n'a pas été mesuré ne se notifie pas non plus : zéro serait une mesure
inventée.

Le champ `progress` de cette notification est un `f64`, que l'ADR 0003
n'admet qu'à l'affichage. C'est **une frontière de protocole imposée**, et
c'est la seule du serveur : elle se traverse en un point unique et nommé
(`crates/mcp/src/tools/render/progress.rs`). Ce qui la traverse est un
pourcentage entier borné de 0 à 100, converti une fois et jamais relu, avec
`total` à 100 pour que le client montre une barre et non un indicateur
indéterminé. Aucune des quatre raisons de l'ADR 0003 ne s'y applique : les
deux valeurs sont exactes en binaire, rien n'est comparé, rien n'est
ordonné, rien n'est reformaté. **Aucun `f64` n'entre dans un objet de
réponse**, qui garde l'entier.

Une notification perdue ne change pas la réponse : le client n'a plus de
canal, la réponse en a encore un. Un jeton dont la requête a déjà reçu son
`notifications/cancelled` ne reçoit rien : `rmcp` jette la réponse d'une
requête annulée, et lui adresser une notification serait écrire à une
requête que le client a close.

**Écart assumé à la spécification : `progress` ne croît pas.** La
spécification veut que la valeur augmente à chaque notification. La forme à
trois outils (« Annulation et opérations longues ») n'émet qu'une
notification par interrogation, sans rien retenir d'un appel à l'autre :
deux interrogations d'un rendu dont l'avancement n'a pas bougé portent deux
fois la même valeur, et un jeton que le client repose sur un autre rendu
porte la mesure de celui-là, fût-elle inférieure. L'alternative — retenir
la dernière valeur émise par jeton et taire ce qui ne croît pas — a été
écartée pour trois raisons : rien n'attache un jeton à un rendu, si bien
qu'un jeton reposé sur un second rendu serait *tu* au lieu d'être notifié ;
un jeton est un `_meta` de requête, choisi par le client et de forme libre,
et le retenir ferait croître une table que rien ne vide ; et le client de
référence lit la dernière valeur reçue plutôt qu'une série. L'écart se lit
dans les tests (`tools/render/tests/notifying.rs`) : les deux cas y sont
fixés, et les rendre monotones les ferait tomber — c'est alors ce
paragraphe qu'il faudrait reprendre.

### Identifiants

Un identifiant est **une chaîne**, jamais un nombre JSON :

- une entité du domaine (clip, piste, média, calque, marqueur, région,
  groupe de liens) s'écrit par la forme décimale de son `u64` : `"12"`,
  sans préfixe de famille. Le compteur unique du domaine fait qu'une
  valeur ne désigne qu'une entité, et le nom du paramètre dit la famille ;
- un rendu (`render_id`), une passe de localisation (`run_id`) et tout
  autre processus du serveur portent une chaîne opaque, choisie par
  l'outil qui les crée, que l'agent recopie sans l'interpréter.

Un paramètre ou un champ qui désigne une entité par son identifiant se
nomme `<famille>_id` : `clip_id`, `track_id`, `media_id`, `layer_id`,
`render_id`, `run_id`. L'identifiant propre d'un objet rendu dans une
liste se nomme `id`. Une chaîne qui n'est pas la forme décimale d'un
`u64` est refusée par `invalid_id`, avec le nom du paramètre en détails.

### Pagination

Un outil dont la réponse est une liste qui peut grandir (`media_list`,
`timeline_inspect`, un transcript) est paginé par deux paramètres et un
champ :

- `limit` : entier, nombre d'éléments par page ; chaque outil déclare sa
  valeur par défaut et son maximum dans son schéma, et refuse au-delà par
  `invalid_limit` avec le maximum en détails, sans rabattre en silence ;
- `cursor` : chaîne opaque, absente pour la première page, recopiée de
  `next_cursor` de la page précédente ; un curseur forgé, ou périmé
  parce que l'état a changé depuis, est refusé par `invalid_cursor` ;
- `next_cursor` : dans la réponse, `null` sur la dernière page.

### Erreurs

Un outil qui refuse rend un **résultat d'outil** avec `is_error: true` et
un objet à trois champs, en `structured_content` et en bloc texte :

```json
{
  "code": "overlap",
  "message": "piste TrackId(0) : les clips ClipId(1) et ClipId(2) se chevauchent",
  "details": { "track": "0", "a": "1", "b": "2" }
}
```

- `code` est le contrat : `snake_case` ASCII, unique sur tout le serveur,
  tous domaines confondus. Un code ne se renomme pas et ne se réattribue
  pas ; un code qui ne sert plus est retiré et reste listé comme retiré
  dans `docs/mcp/erreurs.md` (SV-163). L'agent réagit au code.
- `message` est celui du domaine, en français, sans point final, tel que
  la CLI le montre : jamais une trace de pile, jamais un chemin absolu
  hors racines.
- `details` porte ce que le refus nomme — les identifiants, en chaîne,
  sous les noms des champs de la variante — ou `null`. Un refus qui en
  enveloppe un autre (`link_failed`) porte le refus enveloppé en `source`,
  sous la même forme à trois champs.

Chaque variante d'`Error` de chaque domaine a son code, dans une table du
crate `mcp` (`crates/mcp/src/error/<domaine>.rs`) : un `match` sans
joker, pour qu'une variante nouvelle ne compile pas sans son code, et un
test sur un exemplaire de chaque variante (`fixtures::errors` du domaine)
qui vérifie un code non vide, unique, en `snake_case`, et le message
inchangé. Le code est le `snake_case` du nom de la variante au moment où
la table s'écrit ; quand deux domaines ont une variante du même nom, la
table écrite en second qualifie la sienne (`synthesis_text_too_long`),
la première ne bouge pas. `timeline` a sa table avec cet ADR ; `media`,
`render`, `speech` et `project` reçoivent la leur avec leurs outils
(SV-142, SV-152, SV-148, SV-141), et SV-163 vérifie l'ensemble.

Les codes de l'adaptateur lui-même, hors domaine, suivent la même forme :
`no_project` (SV-141), `exclusive_params`, `unknown_render` et `no_ffmpeg`
(SV-152), `path_outside_roots` (SV-164), `unknown_mute_track` et
`invalid_variant` (SV-484), `timeout` (SV-493, partagé avec la table des
médias, « Annulation et opérations longues »), et ceux de cet ADR
— `invalid_params`, `invalid_time`, `invalid_id`, `invalid_cursor`,
`invalid_limit`, `response_too_large`.

Des paramètres qui ne correspondent pas au schéma — champ obligatoire
absent, type JSON faux, champ inconnu, membre d'énumération inconnu —
sont refusés avant que l'outil ne tourne, sous la même forme, par le code
`invalid_params` : `message` dit `paramètres hors schéma : ` suivi de la
phrase de `serde`, qui nomme le champ fautif et ce qui était attendu ;
`details` vaut `null`. Le routeur de `rmcp` rend ce refus en bloc texte
seul, sans code (« Contexte ») : le serveur réécrit ce résultat avant de
le rendre, pour que l'agent n'ait qu'une forme de refus à lire (SV-140).
Ce que le schéma ne sait pas exprimer — la forme d'un temps, d'un
identifiant, d'un chemin, d'un curseur — est déclaré `string` et validé
par l'outil, qui refuse par son propre code : l'agent lit le refus et
corrige.

Une **erreur JSON-RPC** (`Err(ErrorData)`) reste à ce que le serveur ne
peut pas router : outil inconnu ou désactivé, que le routeur de `rmcp`
refuse par `-32602` (« tool not found ») ; défaillance du serveur sans
rapport avec l'opération, verrou empoisonné, panique d'un outil (SV-219)
ou transport coupé (`-32603`). Le client rend ces erreurs opaques à
l'agent ; c'est
acceptable parce qu'un client n'appelle que les outils que `tools/list`
lui donne, et qu'une défaillance du serveur ne se corrige pas en changeant
l'appel.

### Taille de réponse

Le JSON d'une réponse d'outil — `structured_content`, une fois — tient en
**64 Kio** (65 536 octets UTF-8). Les blocs image ne comptent pas et ont
leur propre plafond, fixé par l'outil (256 Kio pour une image de `preview`,
32 Kio pour une vignette). Un outil qui pourrait dépasser pagine, ou
écrit dans un fichier ou une ressource et rend son chemin ; un outil
paginé borne son `limit` pour qu'une page pleine tienne, et un test le
prouve sur `fixtures::large(10_000)`. Un dépassement malgré tout est le
refus `response_too_large`, jamais une troncature silencieuse.

`preview_frame` est devenu l'op `frame` de `preview` (« Nommage ») ; les
deux plafonds d'image le suivent, et se lisent désormais par op.

### Idempotence

- Un outil de lecture n'a pas d'effet, et rend la même réponse pour le
  même état.
- Une écriture sur la timeline est une étape d'historique ; sa réponse
  porte `history_position`, et `timeline_undo` la défait. Il n'y a pas de
  clé d'idempotence côté client : un seul opérateur, sur stdio ; une
  réponse perdue se rattrape en relisant l'état, que chaque écriture rend
  en résumé.
- Un outil qui lance (`render_start`, `localize_run`) lance à chaque
  appel, avec un identifiant neuf ; rien n'est dédoublonné.
- Un outil qui arrête (`render_cancel`) est idempotent : sur un rendu
  fini ou déjà annulé, il rend l'état, `is_error: false`.
- Une décision (`localize_approve`) se prend une fois ; une seconde sur
  la même étape est un refus, dont le code est nommé par SV-155 et dont
  les détails portent la décision déjà enregistrée.

### Annulation et opérations longues

Un appel d'outil dure quelques secondes au plus. Ce qui peut durer
davantage — rendu, transcription, synthèse, localisation — prend l'une
des deux formes, et le ticket de l'outil dit laquelle :

- un outil qui lance et rend un identifiant, un outil d'état, et un
  outil d'arrêt quand l'opération s'arrête (`render_start`,
  `render_status`, `render_cancel` ; `localize_run`, `localize_status`),
  l'état lisible aussi en ressource (SV-152, SV-155, SV-157). C'est
  **l'outil d'état** qui rapporte la progression par
  `notifications/progress`, au rythme où l'agent interroge, et non l'outil
  qui lance : un jeton posé sur le lancement ne vaudrait plus rien dès sa
  réponse rendue (« Progression ») ;
- un appel unique qui rapporte sa progression par `notifications/progress`
  quand le client a fourni un `progressToken`, et qui s'arrête à
  `notifications/cancelled` (le `CancellationToken` de la requête).

Les deux formes se distinguent donc par la durée d'un appel — trois appels
courts contre un appel qui dure —, jamais par la notification, que toutes
deux émettent.

Dans les deux cas, annuler tue le processus enfant (ffmpeg, whisper),
retire les fichiers partiels, et se rapporte comme un état, pas comme un
refus.

**Tout appel répond dans un délai limite** (SV-493). Passé ce délai, le
serveur cesse d'attendre et rend le refus `timeout`, `details` portant
`tool` et `limit_ms` ; le fil de l'outil, qu'aucun moyen ne tue, est
laissé à lui-même. `project_open` a le sien, court (60 s), et rend le
verrou du projet à l'expiration ; tout autre appel a 600 s. Les outils qui
rendent la main par un suivi répondent dès la mise en file, bien en deçà.
Le code est celui que la table des médias donne déjà à un processus tué à
son délai : les deux disent une attente qui a cessé, et l'agent y réagit
pareil. Chaque appel laisse aussi une ligne de journal à son arrivée
(outil, session, requête) et une à sa réponse (durée, issue : `ok`, le
code du refus ou celui d'une défaillance).

### Versionnage

Le contrat d'un outil est son schéma dans `tools/list` et cet ADR. Un nom
d'outil ne porte pas de version, et deux versions d'un outil ne
coexistent pas : l'agent lit `tools/list` à chaque session, il n'épingle
rien. Le changement se voit dans l'instantané de `tools/list` (SV-140),
qu'une PR relit. Avant la 1.0 (ADR 0011), tout peut changer par cette
voie. À partir de la 1.0 : ajouter un paramètre facultatif, un champ de
réponse ou un code est compatible et monte la version mineure de
`serverInfo.version` ; retirer ou renommer un paramètre, un champ, un
outil ou un code, ou changer un type, monte la version majeure. Le
format d'erreur à trois champs et les formes de cet ADR ne changent que
par un ADR qui le remplace.

## Conséquences

- `crates/mcp/src/error.rs` : `ToolError { code: &'static str, message:
  String, details: Option<Value> }`, `tool_error(code, message)`,
  `with_details`, `into_call_result` (par
  `CallToolResult::structured_error`), `From<ToolError> for
  CallToolResult` et `IntoCallToolResult`, pour qu'un outil rende
  `Result<_, ToolError>` au routeur de `rmcp`. `error/timeline.rs` :
  la table de `timeline::Error`, ses `details`, `From<timeline::Error>
  for ToolError` ; son test passe chaque exemplaire de
  `svarog_timeline::fixtures::errors`, exposé pour cela derrière la
  feature `fixtures` — c'est le second usage du module d'exemplaires
  (docs/INGENIERIE.md § 3.4).
- Le crate `mcp` dépend de `svarog-timeline`, `serde`, `serde_json` et
  `thiserror`, versions du workspace.
- Chaque champ de temps coûte deux champs en sortie. Sur
  `timeline_inspect`, c'est de l'ordre de 40 octets par clip ; la
  pagination borne la page, pas cet ADR.
- Chaque outil paginé porte un test de taille de page ; chaque outil qui
  lit un temps, un identifiant ou un curseur porte le test de son refus.
- La réécriture du refus de schéma en `invalid_params` arrive avec
  SV-140, et son test : un champ absent, un type faux, un champ inconnu.
  Elle lit la phrase que `rmcp` écrit ; ce test casse si une montée de
  version de `rmcp` la change.
- Chaque table de codes est du code écrit à la main, une ligne par
  variante, que le compilateur réclame : c'est le prix d'un code qui ne
  change pas quand une variante est renommée.
- Le catalogue de § 8 et quatre tickets nomment des outils autrement que
  cet ADR ; ils sont ajustés par les tickets qui les portent, cet ADR ne
  les modifie pas :
  - `docs/INGENIERIE.md` § 8 : `transcribe`, `synthesize`,
    `fit_audio_to_segments`, `waveform`, `scene_detect`, `undo`, `redo`,
    `export_otio`, `import_otio` → les noms en gras ci-dessus, par
    SV-253.
  - SV-148 : `transcribe`, `synthesize`, `voices` → `speech_transcribe`,
    `speech_synthesize`, `speech_voices` ; `transcribe { media }` →
    `media_id` ; et le ticket choisit l'une des deux formes d'opération
    longue, `transcribe` synchrone sans progression n'en est aucune.
  - SV-151 : `waveform`, `silences`, `scene_detect` → les trois op de
    `media_analyze` (SV-159).
  - SV-153 : `export_otio`, `import_otio` → les deux op de `otio`
    (SV-159).
  - SV-154 : `undo`, `redo` → `timeline_undo`, `timeline_redo`.
  - SV-142 `media_info { id }` → `media_id` ; SV-146 `replace_track {
    track, media }` → `track_id`, `media_id` ; SV-143 « temps en
    `HH:MM:SS.mmm` et en rationnel » → le champ et son `_display`.

Ce que le catalogue arrêté coûte, en plus de ce qui précède :

- **Aucun outil livré ne change de nom.** `media_analyze`, `preview` et
  `otio` n'existent pas encore : l'instantané `tools/list` de production
  ne bouge donc pas d'un octet avec cet amendement, et aucune PR d'outil
  déjà ouverte n'est à reprendre. Le coût est payé par les tickets qui
  n'ont pas commencé.
- Trois tickets fusionnent : SV-149 et SV-150 n'en font plus qu'un
  (`preview`), SV-151 livre un outil au lieu de trois, SV-153 un au lieu
  de deux. Leur taille ne change pas — le travail est le même, le
  routeur y gagne trois routes de moins.
- Le catalogue est plein à trente sur trente : il n'y a **aucune marge**.
  Tout outil neuf passe par un amendement de « Nommage », et la première
  place à libérer est nommée (`speech_voices`, § « La soupape »).
- **Cet amendement est lui-même un écart, et il est assumé.**
  `docs/adr/README.md` pose qu'un ADR fusionné ne change plus — « ni
  retouche, ni correction, ni mise à jour de son en-tête » — et n'admet
  aucun statut « amendé » : la voie conforme était un ADR qui remplace
  0007 en entier. Elle a été écartée ici parce qu'elle aurait recopié
  sept cents lignes et forcé une relecture de décisions que ce ticket
  n'ouvre pas (erreurs, idempotence, versionnage), pour ne trancher
  qu'un paragraphe. Le dépôt pratique d'ailleurs déjà l'amendement en
  place pour ce fichier : la PR de SV-152 y a ajouté la grammaire des
  durées d'horloge et le § Progression, fusionnée sous `527aeeb`.
  L'en-tête reste donc `ticket: SV-139`, sans statut inventé, et la
  contradiction entre la règle écrite et la pratique est une décision
  qui appartient au propriétaire du dépôt, pas à ce ticket.
- SV-159 pose la garde dans `crates/mcp/src/server/tests/budget.rs` :
  le plafond de noms, le décompte exact, l'appartenance au catalogue
  ci-dessus, et la liste fermée des domaines. Les nombres et les trente
  noms y sont **recopiés à la main**, jamais importés d'une constante de
  production ni lus sur le routeur — c'est la règle que `PATH_FORMAT`
  applique déjà dans `server/tests.rs`. L'inégalité `<= 30` est muette
  tant qu'un trente-et-unième outil n'arrive pas ; ce qui mord à chaque
  livraison est le décompte, et ce qui **applique** l'arbitrage est
  l'appartenance au catalogue : livrer `media_waveform` au lieu de
  `media_analyze` tombe en nommant le nom.
- **Aucun plafond d'octets n'est posé sur le catalogue.** La mesure
  ci-dessus dit qu'il n'y a rien à garder de ce côté : les deux formes du
  catalogue **publié** pèsent le même poids à 3 % près, et les trois
  fusions du catalogue **cible** se tiennent dans 1,3 %. Un plafond par
  outil serait tombé sur
  la prochaine op de `timeline_edit` — il lui resterait 931 octets sous
  13 Kio, quand les deux dernières op réellement livrées ont coûté
  **1 310 octets pièce** (SV-264, de 8 908 à 11 528) —, c'est-à-dire au
  milieu du périmètre d'un ticket de montage, pour une raison étrangère à
  son travail. Une garde ne se pose pas pour tomber chez le voisin. Si
  une dérive de poids doit être détectée un jour, l'unité déjà décidée
  par « Taille de réponse » est **64 Kio**, et ce serait un détecteur,
  dit comme tel, pas un budget.

## Alternatives rejetées

### Identifiants en nombre JSON

- Un `u64` au-delà de 2^53 se lit faux dans un client JavaScript, sans
  erreur. Les identifiants d'un projet n'en approchent pas ; ceux d'un
  rendu ou d'une passe ne sont pas des entiers du tout, et deux formes
  d'identifiant seraient à documenter, valider et tester.
- Un agent ne calcule jamais sur un identifiant : le nombre n'apporte rien
  que la chaîne n'apporte.

### Identifiants préfixés par la famille (`"clip:12"`)

- Le compteur unique du domaine rend le préfixe redondant : `12` ne
  désigne qu'une entité. Le nom du paramètre (`clip_id`) dit déjà la
  famille ; un préfixe contradictoire (`track_id: "clip:12"`) serait une
  troisième forme d'erreur à définir.
- Le fichier projet écrit l'entier nu (ADR 0005) : la chaîne décimale est
  la même valeur, sans seconde grammaire.

### Temps en secondes décimales

- Exclu par l'ADR 0003 : `"2.5"` se lit, mais `"0.0333333"` n'est plus
  `1/30`, et l'agent écrirait ce qu'il a lu. Le rationnel se recopie sans
  perte.

### Temps en objet `{ "rational", "display" }`

- Asymétrique : l'entrée serait une chaîne et la sortie un objet, et
  l'agent ne pourrait plus recopier un champ de réponse dans un
  paramètre. Deux champs frères gardent la symétrie : `x` se recopie,
  `x_display` se lit.

### `HH:MM:SS:FF` en entrée

- Un compteur de trames dépend de la cadence, et le non-drop-frame de
  `Display` prend 3,6 s de retard par heure à 29,97 i/s (SV-023). Deux
  formes à quatre groupes de chiffres se confondent à l'œil ; une seule
  forme horaire, à la milliseconde, exacte.

### Paramètres en `camelCase`

- C'est la convention du protocole MCP lui-même (`progressToken`,
  `nextCursor`), mais les paramètres des outils sont nos structures
  Rust, en `snake_case`, générées telles quelles : une renomination
  `serde` sur chaque champ est une source d'écart entre le schéma et le
  code, pour un gain nul — l'agent lit le schéma.

### Refus métier en erreur JSON-RPC

- Le client rend une erreur de protocole opaque (« Tool result missing
  due to internal error ») : l'agent ne voit ni le code ni le message,
  et ne peut pas réagir. § 2.6 l'exclut ; `rmcp` trace la même
  frontière, et y range depuis 1.8.0 les paramètres qui ne se
  désérialisent pas.

### Refus de schéma laissé sous la forme texte de `rmcp`

- L'agent lirait deux formes de refus, dont une sans code, et réagirait
  à une phrase pour ce refus-là seulement. La réécriture tient en une
  fonction à la frontière, et un test la garde.

### Codes numériques, ou préfixés par le domaine

- Un numéro se lit dans une table ; un mot se lit seul, et l'agent
  raisonne en mots. Un préfixe (`timeline_overlap`) répète ce que
  l'outil appelé dit déjà, et allonge chaque code de la table ; l'unicité
  sur tout le serveur est tenue par un test, pas par un préfixe.

### Pagination par `offset` ou par numéro de page

- Un décalage se décale : une insertion entre deux pages fait sauter ou
  répéter un élément sans que rien ne le dise. Un curseur opaque porte
  l'état qu'il faut pour reprendre, et un curseur périmé se refuse.

### Troncature à 64 Kio

- Une réponse tronquée est une réponse fausse que l'agent lit comme
  complète. Paginer, ou rendre un chemin, garde chaque réponse entière.

### Outils versionnés dans le nom (`timeline_edit_v2`)

- Deux versions coexistantes comptent double dans un budget de trente, et
  l'agent n'épingle rien : il lit `tools/list` à chaque session. Le
  schéma et `serverInfo.version` portent la compatibilité.

### Tâches MCP (SEP-2663) pour les opérations longues

- Le protocole 2026-07-28 les définit, `rmcp` 3.3.0 les modélise, mais
  aucun client ciblé n'est vérifié comme les prenant en charge, et le
  triplet lancer/état/arrêter marche avec tout client, sur toute
  version. Un ADR ultérieur pourra remplacer le triplet par les tâches
  quand le client de référence (SV-161) les lira.

### Clé d'idempotence fournie par le client

- Utile sur un réseau où une requête se rejoue ; sur stdio, avec un seul
  opérateur et un historique qui se défait, c'est un paramètre de plus sur
  chaque écriture, et un registre de clés à garder, pour un cas qui se
  rattrape en lisant l'état.

### Fusionner par forme jusqu'à trente, famille par famille

- C'était l'angle attendu de SV-159 : un `render` à trois op, un
  `preview`, un `subtitles`, un `project`, et ainsi de suite jusqu'au
  compte, en comptant sur la fusion pour rendre des octets. **La mesure
  retourne l'argument.** Sur les schémas réels de
  `feat/SV-147-sous-titres`, prose du tronc laissée nulle — au plus
  favorable à la fusion —, les cinq familles candidates rendent 17, 6 et 4
  octets et en **coûtent** 29 et 64 ; seize noms ramenés à sept
  **alourdissent** le catalogue de **66 octets**, et de **663** dès qu'on
  donne à chaque outil composé la prose que la densité mesurée lui prédit.
  Fusionner pour tenir la lettre d'un plafond de noms est donc un échange
  perdant, de 0,2 % à 2,3 %.
- Le gain n'existe pas parce que le poids n'est pas dans les noms : ils
  pèsent **359 octets de transport sur 28 804, soit 1,2 %** du catalogue,
  quand les descriptions en pèsent **68,4 %**. La fusion ne rend des
  octets qu'en proportion des `$defs` que ses branches partagent —
  `insert` et `overwrite`, qui partagent `SourceParams`, rendent 628
  octets pour une place ; `move` et `slip`, qui ne partagent rien, en
  coûtent 11 — et aucune des trois fusions retenues ne partage de `$defs`.
- Ce qui reste vrai de l'angle : la fusion par forme est le bon patron,
  mais pour une raison de **surface**, pas de balance, et le critère qui
  la sélectionne est celui de « Nommage ». Les trois fusions retenues
  coûtent ensemble de 87 à 385 octets, et c'est écrit plutôt que caché.

### Déplacer les lectures en ressources pour libérer des places

- La spécification 2025-06-18, § Resources, « User Interaction Model »,
  les veut **pilotées par l'application** : la sélection par le modèle
  n'est qu'une des trois façons dont un hôte *peut* les exposer, et « the
  protocol itself does not mandate any specific user interaction model ».
- Pour un produit dont l'opérateur **est** le modèle, mettre derrière une
  ressource une lecture dont l'agent a besoin de lui-même, au milieu
  d'une boucle, revient à parier sur l'hôte : `timeline_inspect` et
  `media_info` — que l'agent relit pour connaître la durée d'un média
  avant de poser un clip — restent des outils.
- La règle tenable est plus étroite, et elle est retenue sous « La
  soupape » : une ressource convient à ce qui est **consulté**, pas à ce
  qui est **relu**.
