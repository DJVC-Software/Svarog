# ADR 0015 — `schemars` dans le domaine
statut: accepté
date: 2026-09-27
remplace: —
ticket: SV-118

## Contexte

SV-118 publie le schéma JSON du fichier `.svarog` : « les outils externes et
les agents veulent le schéma, pas deviner ». Le fichier publié doit décrire ce
que le dépôt écrit **vraiment**, version comprise, le schéma 1 étant gelé par
SV-110 et ses migrations par SV-111.

Deux règles de `docs/INGENIERIE.md` se heurtent :

- § 2.2, **Dépendances du domaine** : « `std`, `serde` (derive uniquement),
  `thiserror`. Rien d'autre. Cette liste est **fermée** ; l'étendre est une
  décision d'architecture (ADR). »
- § 3.4 : « Pas de code mort, pas de fonction "au cas où" » — et un schéma
  écrit à la main redit une forme que `serde` décide déjà, donc peut la
  démentir sans que rien ne le dise.

Ce que le fichier assemble vit dans trois crates de domaine : `timeline`,
`media`, `speech`. Un schéma dérivé des types qui l'écrivent demande donc
`schemars` dans ces trois crates ; un schéma écrit à la main ne le demande
nulle part, mais redit 47 formes.

Les mesures qui ont tranché, prises sur une copie du workspace avant toute
ligne écrite dans le dépôt :

- **Le dérivé décrit juste ce que le dépôt écrit.** `schemars` honore
  `#[serde(try_from / into / transparent)]` : un `Timecode` sort en
  `{"type": "string"}`, pas en `{num, den}`. Le schéma dérivé nu valide les dix
  projets que le dépôt sait écrire, **zéro violation, sans un seul attribut
  correctif**, jugé par un validateur réel (boon 0.6.1, draft 2020-12).
- **Les invariants se posent par attribut, pas par une forme redite.** Sur 47
  textes mutés, le dérivé nu laisse passer 25 de ceux que le lecteur refuse ;
  `#[schemars(extend(…))]`, `inline` et `with` en ferment 18, et 7 restent. Un
  seul écart va dans l'autre sens : le `uniqueItems` que `BTreeSet` fait naître
  refuse ce que le lecteur accepte, et devait donc s'**éteindre**.
- **Un schéma écrit à la main ne gagne rien sur les refus.** Le plafond mesuré
  des deux conceptions est le même : 7 angles morts résiduels, exactement les
  mêmes, tous hors de portée de JSON Schema 2020-12 (bornes d'entier dans une
  fraction en chaîne, chevauchement de clips, intégrité d'un lien, doublon de
  glossaire à la casse, borne d'un `u64`).
- **Le dépôt a déjà tranché la même question.** L'ADR 0007 l. 109-111 : « Le
  schéma de chaque outil est généré depuis une structure Rust (`schemars`,
  SV-140) », et `crates/mcp/src/schema.rs` l'écrit en une phrase : « généré
  depuis sa structure de paramètres, **jamais écrit à la main** ». La frontière
  posée là était l'adaptateur MCP ; celle-ci est le domaine.
- **Aucun crate neuf n'entre.** `schemars 1.2.2` est déjà dans l'arbre normal
  du dépôt par `rmcp 3.3.0`, avec ses features `derive` et `std` déjà actives ;
  licence MIT ; `cargo deny check` vert.

## Décision

**La liste fermée de § 2.2 s'ouvre à `schemars`, en `derive` et attributs
seulement, derrière une feature `schema` désactivée par défaut.**

- Les crates `timeline`, `media`, `speech` et `project` prennent
  `schemars = { workspace = true, optional = true, features = ["derive", "std"] }`
  et une feature `schema = ["dep:schemars"]`. `std` est requise : c'est derrière
  elle que `PathBuf` et les types de `std::collections` ont une implémentation.
- Le domaine n'appelle pas `schemars`. Il porte
  `#[cfg_attr(feature = "schema", derive(schemars::JsonSchema))]` et ses
  attributs, rien d'autre : aucune fonction, aucun type public, aucune
  signature ne change. 49 sites dans 30 fichiers.
- **Trois schémas s'écrivent à la main**, chacun parce que le derive seul
  mentirait, et chacun sous une épreuve qui le compare à ce que le type
  sérialise :
  - `timeline::schema::Resolution` — `#[schemars(inner(range(min = 1)))]` sur un
    `(u32, u32)` n'a **aucun effet** (mesuré : les `prefixItems` restent à
    `minimum: 0`), alors que `TimelineSettings::new` refuse une dimension nulle ;
  - `timeline::schema::Members` — `uniqueItems: true`, que `BTreeSet` fait
    naître, est **plus strict que le lecteur** : `[1, 1, 6]` est accepté par
    `Project::from_json`, l'ensemble dédupliquant en silence ;
  - `project::schema::SchemaVersion` — la version sort en `{"const": N}`, `N`
    valant `CURRENT_SCHEMA`, et non en entier quelconque : avant de rien
    typer, `format::check_schema` refuse un schéma plus récent et la chaîne
    des migrations amène un schéma passé au courant, donc le typage ne voit
    jamais d'autre valeur.
- `svarog_project::schema_json()` assemble le schéma publié et l'écrit par
  `format::write`, l'écriture canonique du fichier de projet : clés triées à
  tous les niveaux, donc indifférente à `preserve_order` par construction et
  non par espérance. Elle trie en plus chaque tableau `required`, qui décrit un
  ensemble, et retire des `description` ce qui n'est que du Rust.
- **Ne pas dériver sur un type qui partage un `schema_name()` avec un autre.**
  `timeline::timeline::serialize::{Stored, Unvalidated}` portent tous deux
  `#[serde(rename = "Timeline")]` ; mesuré, `schemars` n'en garde **qu'un seul**
  `$defs/Timeline`, y fait pointer les deux `$ref`, et ne dit rien — ni erreur,
  ni avertissement. Le schéma décrirait deux formes différentes comme une
  seule. Seul `Stored`, celui que le fichier relit, porte le derive.

## Conséquences

- La promesse que `crates/timeline/Cargo.toml` écrit déjà tient :
  `cargo tree -e normal -p svarog-timeline` ne montre que `serde` et
  `thiserror`. Mesuré après la décision, avec la dépendance en place.
- **Le garde-fou vaut pour un consommateur tiers, pas pour le workspace.** Les
  features sont additives : `project` active `schema` pour ses propres épreuves,
  et SV-173 l'activera depuis la CLI, donc un `cargo build --workspace`
  l'allumera toujours. Ce que la feature protège est qui consomme
  `svarog-timeline` seul.
- Les épreuves du schéma publié demandent un validateur réel en
  `dev-dependencies` de `project` : `boon = "=0.6.1"` (MIT OR Apache-2.0), et
  avec lui quatre crates neufs dans le `Cargo.lock` (`ahash`, `appendlist`,
  `fluent-uri`, `borrow-or-share`, `version_check`). Aucun n'entre dans un
  arbre normal. Un contrôle écrit dans le dépôt partagerait le bogue du schéma
  qu'il juge, et `pattern` en JSON Schema est de l'ECMA-262, non du `regex` de
  Rust.
- Un champ ajouté à un type du fichier change le schéma engendré, donc fait
  tomber la comparaison d'octets : la régénération du fichier publié devient
  une étape de toute PR qui touche la forme écrite. C'est le but.
- La doc rustdoc du domaine devient du texte publié. Les doctests et les liens
  intra-doc en sont retirés au moment de publier, sous épreuve ; la prose, elle,
  part telle quelle dans un fichier que des tiers lisent.

## Alternatives rejetées

### Écrire le schéma à la main dans `project`

La liste de § 2.2 resterait fermée et aucun ADR ne serait nécessaire. Rejetée
sur trois mesures : le plafond des refus est le **même** (7 angles morts contre
7), donc rien n'est gagné là où la conception se disait supérieure ; les 47
`$defs` seraient redits à la main, et l'argument qui la portait — « `schemars`
publierait `Timecode { num, den }` là où le fichier porte `"1600/48000"`, donc
16 `impl` à écrire » — est **faux** : `$defs/Timecode` vaut
`{"type": "string"}`, et il en faut trois, pour des invariants, pas pour des
formes. Enfin le dépôt a déjà pris position contre, ADR 0007.

### Dériver sans feature, `schemars` en dépendance normale du domaine

Plus simple, et honnête sur le fait que le workspace l'allumera de toute façon.
Rejetée parce qu'elle rend la promesse de `crates/timeline/Cargo.toml`
invérifiable : un consommateur tiers de `svarog-timeline` prendrait `schemars`
et ses transitifs sans l'avoir demandé, et plus aucune commande ne dirait que
le domaine est resté à trois dépendances.

### Un `$id` dans le fichier publié

Rejetée pour l'instant : un `$id` non résolvable est pire que pas de `$id`. La
décision va avec SV-173, qui saura où le fichier est servi, et avec SV-020 pour
le domaine.
