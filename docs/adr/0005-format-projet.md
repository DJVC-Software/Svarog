# ADR 0005 — Format de projet
statut: accepté
date: 2026-09-15
remplace: —
ticket: SV-110

## Contexte

Un projet Svarog est ce qu'un agent ouvre, modifie par centaines
d'opérations, sauvegarde et rouvre — six mois plus tard, sur un autre poste,
dans une autre version du logiciel (jalon M5 de `docs/INGENIERIE.md` § 6.4).
Ce que les domaines savent déjà écrire fixe la matière :

- `timeline` se sérialise entière par `serde` (SV-040) : le temps en
  `"num/den"`, les couleurs en `"#rrggbbaa"`, les index jamais, et la
  relecture rejoue les invariants. Son instantané de référence est dans
  l'ordre de déclaration des champs, et sa relecture refuse
  `schema_version` : « la version du schéma appartient au fichier projet, pas
  au domaine ».
- `media` écrit son `MediaIndex` par derive, les entrées sous leur
  identifiant, chaque entrée avec un chemin, une empreinte et une date
  d'import en secondes Unix (SV-053) ; le fichier qui le porte est
  explicitement laissé à `project`.
- `speech` écrit son `Glossary` par sa liste `entries` (SV-105), et
  `LanguageTag` par sa chaîne BCP 47.

Les règles du document d'ingénierie en jeu :

- § 5.4 : « Le format `.svarog` a sa propre version, indépendante » du semver
  du logiciel.
- § 7 : un fichier `.svarog` est une entrée externe, validée à la frontière ;
  aucun secret n'y entre.
- § 3.1 : le parseur `.svarog` est une cible de fuzz nocturne.
- § 4.2 : l'ouverture d'un projet de 10 000 clips coûte moins de 200 ms.
- § 5.1 : la CI joue les tests sur trois OS ; ce qu'un test écrit doit y être
  identique à l'octet.

Ce qui suit dans le jalon dépend de la forme choisie ici : les migrations de
schéma (SV-111) transforment le fichier avant de le typer, la sauvegarde
atomique (SV-112) l'écrit, le relink (SV-113) résout ses chemins, l'export
OTIO (SV-116) le traduit, le schéma JSON publié (SV-118) le décrit, et la
localisation (jalon M6) pose ses artefacts à côté de lui.

## Décision

### Un fichier JSON, extension `.svarog`

Le projet est **un fichier texte JSON, UTF-8, extension `.svarog`**, un objet
à la racine. Les caractères non ASCII s'écrivent tels quels, jamais échappés :
« Сварог » se lit dans un diff.

### Une écriture canonique

Le texte écrit ne dépend que du contenu du projet, jamais du code qui l'a
écrit ni de l'OS. Les règles, appliquées par `Project::to_json` :

- indentation de deux espaces, un élément ou une paire clé-valeur par ligne
  (l'écrivain `pretty` de `serde_json`) ; un tableau ou un objet vide tient sur
  sa ligne (`[]`, `{}`) ;
- dans chaque objet, **`schema_version` d'abord**, puis les autres clés dans
  l'**ordre des octets UTF-8** (celui de `Ord` pour `str`) : `Z` avant `a`,
  `z` avant `é` ; la règle est la même à tous les niveaux et
  `schema_version` n'existe qu'à la racine, les domaines la refusent ;
- une carte s'écrit dans l'ordre textuel de ses clés, pas dans l'ordre de
  leurs valeurs : `"10/1"` précède `"2/1"` ; le lecteur relit une carte par
  ses clés et ne s'en soucie pas ;
- une clé de type `Option` s'écrit toujours, à `null` si elle est vide ;
- fins de ligne `LF`, un saut de ligne final, un seul.

L'écriture passe par une valeur JSON intermédiaire que `project` réordonne
lui-même (`format/canonical.rs`), sans dépendre de l'ordre de
`serde_json::Map` : sa feature `preserve_order`, qu'un crate de l'arbre peut
activer sans qu'une ligne de `project` change, en ferait une carte
d'insertion.

La lecture, elle, ne tient compte ni de l'ordre des clés ni de l'indentation
ni d'une clé `Option` absente : un fichier écrit à la main se lit.

### Une version de schéma, en tête

`schema_version` est un entier `u32`, **première clé de la racine**, qui
compte à partir de 1. Il ne change que quand la forme écrite change, et
chaque changement arrive avec la migration qui lit la version précédente
(SV-111). Il est indépendant de la version du logiciel, qui n'est portée que
par `metadata.app_version`, indicative.

Le lecteur lit `schema_version` **avant tout le reste** et refuse un fichier
plus récent que lui (`Error::SchemaTooNew { found, supported }`) : un
fichier d'un schéma inconnu se refuse par sa version, jamais par le premier
champ qu'on ne lui connaît pas. Il refuse de même un fichier en dessous de
1 (`Error::SchemaBeforeFirst { found }`) : aucun schéma n'a eu ce numéro,
ce n'est pas un fichier ancien. Un fichier d'un schéma passé est migré
jusqu'au courant avant d'être typé (SV-111).

### La structure

```rust
pub struct Project {
    schema_version: u32,          // CURRENT_SCHEMA = 1
    pub metadata: ProjectMeta,
    pub timeline: Timeline,       // svarog_timeline, tel qu'il s'écrit
    pub media: MediaIndex,        // svarog_media, tel qu'il s'écrit
    pub glossary: Option<Glossary>, // svarog_speech, tel qu'il s'écrit
    pub settings: ProjectSettings,
}

pub struct ProjectMeta {
    pub name: String,
    pub created_at: u64,          // secondes Unix
    pub modified_at: u64,         // secondes Unix, dernière écriture
    pub app_version: String,      // logiciel qui a écrit en dernier
}

pub struct ProjectSettings {
    pub source_language: Option<LanguageTag>,
    pub target_language: Option<LanguageTag>,
}
```

- Chaque structure du projet porte `deny_unknown_fields`, comme celles des
  domaines : une clé inconnue est d'un autre schéma ou d'une faute, jamais
  d'un détail à ignorer (§ 7).
- Les domaines s'écrivent tels qu'ils s'écrivent déjà. Ce fichier ne
  redéfinit ni un clip, ni une entrée de média, ni un terme de glossaire ;
  il les assemble. Leurs règles se rejouent à la relecture — invariants de
  la timeline, doublons du glossaire — et un fichier n'a pas plus de droits
  qu'une opération.
- Les dates sont des secondes Unix en entier, comme `imported_at` dans
  l'index des médias : pas de fuseau dans le fichier, pas de dépendance
  calendaire dans le crate. L'horloge est à l'appelant, qui remplit
  `ProjectMeta` : un test la fixe, la persistance (SV-112) la lit sur le
  système.
- `settings` est minimal : les deux langues que la localisation lit avant de
  commencer. Ce qui s'y ajoute passe par une version de schéma.
- L'historique de l'`Editor` (SV-039) ne s'écrit pas : le fichier porte la
  timeline, pas ce qu'on lui a fait. Un projet rouvert a un historique vide.

### Les chemins

Tout chemin écrit dans le fichier — média source, proxy, artefact — est
**relatif au répertoire du fichier projet** quand il peut l'être, absolu
sinon, avec `/` pour séparateur quel que soit l'OS qui écrit. En mémoire,
l'index garde le chemin sous la forme de l'OS ; la conversion se fait à la
sauvegarde et au chargement (SV-113), pas dans les domaines. Un projet copié
avec ses médias se rouvre sans relink.

### Le répertoire frère `<nom>.svarog.d/`

Le fichier reste petit et lisible ; ce qui est lourd ou coûteux à refaire —
transcriptions, synthèses, artefacts d'une passe de localisation
(`<nom>.svarog.d/localize/<run_id>/`, jalon M6) — vit dans un répertoire
frère, `<nom>.svarog.d/`, que le fichier référence par chemin relatif comme
un média. Le fichier suffit à rouvrir le projet ; un artefact absent se
rapporte comme un média absent, il ne bloque pas l'ouverture.

Les fichiers de travail de la persistance — `<nom>.svarog.bak`,
`<nom>.autosave.svarog`, `<nom>.svarog.lock` (SV-112, SV-114, SV-115) —
sont des frères du fichier, nommés par lui, jamais dans `<nom>.svarog.d/` :
ce répertoire ne contient que ce que le projet référence.

## Conséquences

- **L'instantané est le contrat.** `crates/project/src/snapshots/` porte le
  JSON du projet de référence ; un instantané qui change est un changement
  de schéma, avec sa migration, jamais une mise à jour silencieuse. Les
  instantanés des domaines (celui de la timeline en ordre de déclaration)
  restent les leurs : ils disent ce que le domaine écrit, pas la forme du
  fichier.
- **Un diff Git lisible.** Deux sauvegardes d'un même projet donnent le même
  texte ; une opération de montage touche les lignes de ce qu'elle a changé.
  Un champ ajouté ou déplacé dans une structure d'un domaine ne réécrit pas
  le fichier : il apparaît à sa place alphabétique, sous une nouvelle version
  de schéma.
- **Coût mesuré.** `cargo bench -p svarog-project --bench format`
  (`crates/project/benches/format.rs`) écrit et relit un projet de
  10 000 clips (`fixtures::large`, sans média ni glossaire) et en donne la
  taille en tête : 2 678 554 octets sur 110 046 lignes, 1 168 263 octets
  compact. Sur la machine de référence de `docs/perf/timeline.md`, en
  profil `bench`, cinq passes le 2026-09-15 avec d'autres processus à 48 à
  93 % du processeur, médianes de criterion : `to_json`, écriture canonique
  valeur intermédiaire comprise, 46 à 88 ms ; `from_json`, relecture typée,
  racine, version puis invariants, 21 à 82 ms. La pire passe est celle qui
  compte : le budget d'ouverture de § 4.2 (< 200 ms) tient avec la marge
  des migrations et du relink ; SV-121 le mesure sur machine seule et le
  garde dans `docs/perf/project.md`.
- **Deux passes à la lecture.** La version se lit seule, par une structure
  d'un champ, puis le projet se type : un fichier trop récent est refusé
  avant qu'un champ inconnu ne le soit. SV-111 remplace la seconde passe
  par valeur intermédiaire, migrations, puis typage.
- **Les entiers s'écrivent tels quels.** Un lecteur JavaScript perd la
  précision au-delà de 2^53 ; les secondes Unix et les identifiants, servis
  un par un, n'en approchent pas.
- **`deny_unknown_fields` partout** : le lecteur ne tolère rien, donc chaque
  ajout de clé est une migration. C'est le prix de ne jamais perdre une
  donnée en silence.
- **Une dépendance de plus pour `project`** : `svarog-speech`, sans ses
  features par défaut, pour le glossaire et l'étiquette de langue — ni client
  HTTP, ni pile TLS, ni ffmpeg pour écrire un fichier.
- **Ce que les tickets suivants portent**, sans que cet ADR le fasse :
  SV-111 (migrations, fixtures par version, refus d'un schéma trop récent
  avant migration), SV-112 (écriture atomique, `.bak`), SV-113 (chemins
  relatifs et relink), SV-118 (schéma JSON publié), SV-211 (fuzz du
  parseur).

## Alternatives rejetées

### JSON dans l'ordre de déclaration des champs

Ce que `serde` écrit par défaut, sans valeur intermédiaire — l'instantané de
la timeline est dans cet ordre.

- L'ordre dépend du code : réordonner les champs d'une structure d'un
  domaine, ou d'une carte selon sa feature, réécrit le fichier entier sans
  que le contenu ait changé. Un diff Git ne distingue plus une opération de
  montage d'un refactor.
- Deux projets égaux peuvent s'écrire différemment selon le chemin qui les a
  construits (`serde_json::Map` avec ou sans `preserve_order`), ce qui rend
  l'instantané fragile à la composition de features du workspace.

### Format binaire (MessagePack, CBOR, bincode)

- Ni lisible, ni diffable, ni réparable à la main : un fichier corrompu est
  perdu là où un JSON tronqué se recoupe à l'éditeur.
- Le gain n'est pas où on le cherche : la relecture typée du JSON de
  10 000 clips tient sous la moitié des 200 ms de budget, machine chargée
  (« Coût mesuré »). Le temps d'ouverture se jouera dans les migrations et
  le relink, pas dans l'analyse.

### TOML ou YAML

- TOML n'est pas fait pour des tableaux d'objets imbriqués sur cinq niveaux
  (`tracks[].clips[].source`) : chaque clip devient un en-tête `[[...]]`
  répété, plus long que le JSON et sans gain de lisibilité.
- YAML est ambigu sans schéma — `on`, `no`, `1:2` changent de type selon le
  lecteur — et `serde_yaml` est déprécié par son auteur depuis 2024, sans
  successeur officiel. `serde_json` est déjà dans l'arbre, par `media`.

### SQLite

- Un fichier binaire : pas de diff, pas de revue de PR d'un projet de
  démonstration, pas de réparation à la main.
- Une base résout des problèmes que le projet n'a pas : accès concurrent
  (le verrou SV-115 l'interdit), requêtes partielles (le projet tient en
  mémoire, § 4.2 le suppose), index (la timeline a les siens). Elle amène
  une dépendance native et un format dont le schéma se migre en SQL, à côté
  des migrations Rust de SV-111.

### Version du schéma égale à la version du logiciel

- Le logiciel change à chaque release, le schéma quand la forme écrite
  change : chaque release deviendrait une migration vide, et un fichier écrit
  par une 1.4 serait « trop récent » pour une 1.3 qui le lit très bien. § 5.4
  l'exclut explicitement.

### Version dans `metadata` plutôt qu'à la racine

- Le lecteur doit la connaître avant de typer quoi que ce soit, et une
  migration (SV-111) travaille sur la valeur brute : une clé de premier
  niveau se lit sans rien supposer du reste. En première ligne du fichier,
  elle se voit aussi dans un diff et dans un `head`.

### Tout dans un seul fichier : archive ou artefacts en base64

- Une archive (zip) est binaire : plus de diff, plus de lecture.
- Des artefacts en base64 gonflent le fichier d'un tiers et le rendent
  illisible ; une synthèse de dix minutes pèse des dizaines de mégaoctets, à
  relire et réécrire à chaque sauvegarde. Le répertoire frère garde le
  fichier à la taille de la description du montage.

### Un répertoire comme projet (`<nom>.svarog/` avec `project.json` dedans)

- Un fichier est ce qu'on ouvre, joint, copie et versionne comme une unité ;
  un répertoire ne l'est ni dans un shell (`cp -r`), ni dans un envoi, ni
  dans un outil qui associe une extension. Le répertoire frère est optionnel
  et le fichier suffit ; l'inverse n'est pas vrai.
