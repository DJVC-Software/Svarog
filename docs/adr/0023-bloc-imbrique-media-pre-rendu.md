# ADR 0023 — Un bloc imbriqué est un média du projet, pré-rendu
statut: accepté
date: 2027-01-01
remplace: —
ticket: SV-525

## Contexte

Le propriétaire veut faire de plusieurs clips, sur une ou plusieurs pistes,
un seul bloc qui se déplace, se coupe et se règle comme un clip : opacité,
transformation, mode de fusion (SV-521), fondus. C'est la séquence imbriquée
de Premiere, le clip composé de Final Cut et de Resolve.

Ce qui existe au 2027-01-01 :

- Un `Clip` lit un média par son `MediaId` ; tous ses réglages (vitesse,
  transformation, fondus, effets, stabilisation) portent sur ce qu'il lit.
  Le domaine de la timeline ne sait rien du fichier.
- L'ADR 0021 a fait des médias générés des entrées de l'index des médias :
  une recette gardée une fois, un fichier rendu dans le cache du projet
  (`<projet>.svarog.d/`) sous une clé de son contenu, un clip qui cite le
  `MediaId`.
- Le rendu compile une timeline en un graphe `filter_complex` : une entrée
  ffmpeg par clip, des `overlay` entre pistes (`crates/render`).
- L'historique (`Editor`) fait un pas par opération publique.
- Le format de projet est au schéma v3 ; les champs récents
  (`transform.blend`, `stabilization`) restent compatibles par
  `#[serde(default)]` et omission d'une valeur neutre.
- Le catalogue MCP est figé à 30 outils.

## Décision

**Le contenu d'un bloc est un `Nest` du domaine, gardé une seule fois dans
l'index des médias, et le bloc est un `Clip` ordinaire qui cite son
`MediaId`.**

- `svarog_timeline::Nest` : des pistes, chacune sous l'identifiant de sa
  piste d'origine, leurs clips aux positions relatives au début du bloc.
  `Timeline::nest_plan` juge une sélection, `Timeline::nest` la retire et
  pose le bloc, `Timeline::unnest` remet les clips à leur place.
- `MediaIndex.nested: BTreeMap<MediaId, Nested { name, nest, frame_rate,
  served }>`, au régime des médias générés : l'index le sérialise, tu quand
  il est vide. Le nom est « Bloc N ». `media_list` et la ressource du projet
  écrivent `file_name` égal au nom et `nested { name, state, progress |
  reason }`.
- Le bloc garde ses propres réglages : ceux du clip qui cite le média.
  Désimbriquer les perd ; désimbriquer un bloc retimé (vitesse, envers,
  image figée) est refusé (`nest_retimed`).

**Un bloc est pré-rendu dans le cache du projet, pas aplati dans le graphe.**

- Fichier : `<projet>.svarog.d/nested/<clé>.mkv`, FFV1 en BGRA (l'alpha du
  bloc est gardé) et PCM 16 bits, écrit sous `.<clé>.partial.mkv` puis
  renommé : un fichier présent est entier.
- Clé : blake3, 32 caractères hexadécimaux, du `Nest` sérialisé, des
  réglages du projet (cadence, résolution) et des empreintes de contenu des
  médias cités. Deux blocs identiques partagent un fichier ; un média
  remplacé change la clé.
- Le pré-rendu compose les pistes du bloc sur du transparent
  (`Shot.clear`) : la piste du fond sur un fond vide, et chaque `overlay`
  suivant en `format=rgb`. Le bloc se pose ensuite dans le montage comme
  n'importe quel média à alpha.
- Il est lancé par la file des rendus du serveur (visible dans
  `render_list`) après chaque imbrication et à l'ouverture d'un projet dont
  un bloc n'a pas son fichier. L'export refuse un bloc dont le fichier
  manque (`nest_pending`).

**Imbriquer et désimbriquer sont chacun un pas d'historique.** `Editor::nest`
et `Editor::unnest` sont des opérations publiques ; la pose du contenu dans
l'index n'en est pas une : annuler une imbrication laisse un contenu que
rien ne cite, sans effet sur le rendu.

**Refus à l'imbrication** : sélection vide (`nest_empty`), sans clip vidéo
(`nest_no_picture`), sur une piste de calques ou de sous-titres
(`nest_wrong_kind`), une transition sur une coupe de la sélection
(`nest_transition`), un groupe de liens coupé (`nest_splits_link`), un clip
resté sur la place du bloc (`overlap`), un plan jugé sur une timeline qui a
changé (`nest_stale`).

**Format** : le champ `nested` est tu quand il est vide ; le schéma v3 est
régénéré. Aucune migration : un projet d'avant se lit tel quel.

**OTIO** : l'export écrit un bloc en `Stack.1` dans sa piste, ses pistes en
enfants, ses réglages de clip dans `metadata.svarog`. L'import d'un `Stack`
imbriqué est renvoyé à SV-526.

**MCP** : `timeline_edit` gagne les opérations `nest { clip_ids }` et
`unnest { clip_id }`, refusées dans un `batch` (`nest_in_batch`) parce
qu'elles posent un média. Aucun outil de plus.

**Fenêtre** : Ctrl+G imbrique la sélection, Ctrl+Maj+G désimbrique le bloc
du dernier clic, au menu Montage et au clic droit. Le pavé d'un bloc porte
deux feuillets et un liseré violets ; tant que son pré-rendu n'est pas
prêt, il est voilé et le dit, et la fenêtre relit le projet chaque seconde.
Ouvrir un bloc par double-clic est renvoyé à SV-526.

## Conséquences

- Un seul exemplaire du contenu : rien ne peut diverger entre deux copies.
  Un bloc coupé en deux donne deux clips qui citent le même média, comme
  une coupe de n'importe quel clip.
- Tous les réglages d'un clip valent pour un bloc sans code de plus :
  opacité, transformation, fusion, fondus, effets, vitesse.
- Mesure : le pré-rendu du bloc de l'épreuve (320×240, 1,2 s, trois clips
  sur deux pistes) prend entre 252 et 357 ms sur le poste de référence. Le
  graphe du montage garde une entrée par bloc, quel que soit son contenu.
- Épreuve (`crates/render/tests/nest.rs`) : un montage avec bloc et le même
  sans bloc sont identiques à l'octet près sur les trames où une seule
  couche se compose. Là où deux pistes du bloc se superposent, l'écart
  moyen est de 0,11/255 et le maximum de 27, aux bords d'une part recadrée :
  sans bloc, la piste haute se pose sur une image déjà réduite en 4:2:0
  (`overlay` en yuv420 par défaut) ; avec le bloc, la composition se fait en
  RGB puis une seule fois en 4:2:0. La borne assertée est une moyenne sous
  0,2/255.
- Le cache `nested/` grandit : FFV1 est sans perte. Son ménage est renvoyé à
  SV-526.
- Tant que le pré-rendu tourne, l'aperçu et l'export attendent ; un échec
  retenu ne se relance qu'à la réouverture ou par une nouvelle imbrication.
- Limites renvoyées à SV-526 : transitions et calques dans un bloc,
  composition prémultipliée d'une opacité partielle au-dessus d'un vide du
  bloc, stabilisation des clips du bloc (rendus non stabilisés), import
  OTIO, progression du pré-rendu dans la fenêtre, ouverture et édition du
  contenu.

## Alternatives rejetées

### Le contenu dans la `Timeline`

Une table de sous-timelines dans la timeline elle-même. Elle double le
régime des médias générés, qui a déjà une clé de contenu, un cache et une
file de rendu (ADR 0021), et chaque opération de la timeline (coupe, copie,
annulation) devrait apprendre à ne pas toucher aux pistes cachées. Le
domaine juge et retire les clips ; le garder est le métier de l'index.

### Copier les clips dans le bloc

Un clip portant ses clips enfants : deux moitiés d'un bloc coupé auraient
deux copies, qui divergeraient à la première édition de l'une.

### Aplatir le bloc dans le graphe

Recompiler chaque clip du bloc dans le `filter_complex` du montage,
décalé et recadré par les réglages du bloc. Chaque réglage du bloc
(vitesse, envers, transformation, fusion) devrait se composer avec ceux de
chaque clip intérieur : un second compilateur, sous la même limite de 40
lignes par fonction. Le graphe grandit avec le contenu, et chaque aperçu
recompose le bloc entier. Le pré-rendu coûte 252 à 357 ms une fois par
contenu, puis rien.
