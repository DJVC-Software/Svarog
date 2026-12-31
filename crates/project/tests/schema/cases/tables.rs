//! Les tables : une ligne par mutation, et le verdict que les deux juges
//! doivent former.
//!
//! Les tables sont ici et la mécanique à côté : c'est cette liste qu'on lit
//! pour savoir ce que le schéma publié tient, et qu'on allonge en ajoutant un
//! cas. `cases.rs` ne fait que l'appliquer.

use super::{Row, Verdict};

use Verdict::{Blind, BothAccept, BothRefuse};

/// Ce que la version du schéma, la racine et les réglages admettent.
pub(super) const VERSION_AND_ROOT: &[Row] = &[
    (
        "clé inconnue à la racine",
        "{\n  \"schema_version\": 2,",
        "{\n  \"author\": \"moi\",\n  \"schema_version\": 2,",
        BothRefuse,
    ),
    (
        "schema_version absent",
        "\"schema_version\": 2,\n",
        "",
        BothRefuse,
    ),
    (
        "schema_version 0",
        "\"schema_version\": 2",
        "\"schema_version\": 0",
        BothRefuse,
    ),
    (
        "schema_version 999",
        "\"schema_version\": 2",
        "\"schema_version\": 999",
        BothRefuse,
    ),
    (
        "schema_version texte",
        "\"schema_version\": 2",
        "\"schema_version\": \"2\"",
        BothRefuse,
    ),
    (
        "settings absent",
        "  \"settings\": {\n    \"source_language\": \"fr\",\n    \"target_language\": \"sr-Latn\"\n  },\n",
        "",
        BothRefuse,
    ),
];

/// Les fractions en chaîne : les trois motifs, contre le vrai lecteur.
pub(super) const RATIONALS: &[Row] = &[
    (
        "position 1.5",
        "\"position\": \"0/1\"",
        "\"position\": \"1.5\"",
        BothRefuse,
    ),
    (
        "position entier nu",
        "\"position\": \"0/1\"",
        "\"position\": 0",
        BothRefuse,
    ),
    (
        "position +1/2",
        "\"position\": \"0/1\"",
        "\"position\": \"+1/2\"",
        BothRefuse,
    ),
    (
        "position 01/2",
        "\"position\": \"0/1\"",
        "\"position\": \"01/2\"",
        BothRefuse,
    ),
    (
        "position -0/1",
        "\"position\": \"0/1\"",
        "\"position\": \"-0/1\"",
        BothRefuse,
    ),
    (
        "position 1/0",
        "\"position\": \"0/1\"",
        "\"position\": \"1/0\"",
        BothRefuse,
    ),
    (
        "position hors i64",
        "\"position\": \"0/1\"",
        "\"position\": \"9223372036854775808/1\"",
        Blind("la borne d'un i64 : un motif compte des chiffres, il ne les additionne pas"),
    ),
    (
        "dénominateur hors u32",
        "\"position\": \"0/1\"",
        "\"position\": \"1/4294967296\"",
        Blind("la borne d'un u32 au dénominateur, pour la même raison"),
    ),
    (
        "vitesse négative",
        "\"speed\": \"1/1\"",
        "\"speed\": \"-1/2\"",
        BothRefuse,
    ),
    (
        "cadence nulle",
        "\"frame_rate\": \"25/1\"",
        "\"frame_rate\": \"0/1\"",
        BothRefuse,
    ),
    (
        "cadence négative",
        "\"frame_rate\": \"25/1\"",
        "\"frame_rate\": \"-25/1\"",
        BothRefuse,
    ),
    (
        "clé end dans un intervalle",
        "\"duration\": \"2/1\",\n              \"start\": \"0/1\"",
        "\"duration\": \"2/1\",\n              \"end\": \"2/1\",\n              \"start\": \"0/1\"",
        BothRefuse,
    ),
];

/// Couleurs, langues, réglages de la timeline, énumérations.
pub(super) const SCALARS: &[Row] = &[
    (
        "couleur invalide",
        "\"color\": \"#ffffffff\"",
        "\"color\": \"#gggggggg\"",
        BothRefuse,
    ),
    (
        "couleur courte",
        "\"color\": \"#ffffffff\"",
        "\"color\": \"#fff\"",
        BothRefuse,
    ),
    // `Rgba` lit les deux casses : le motif doit les lire aussi.
    (
        "couleur en majuscules",
        "\"color\": \"#ffffffff\"",
        "\"color\": \"#FFFFFFFF\"",
        BothAccept,
    ),
    (
        "langue xx-YY-zz",
        "\"source_language\": \"fr\"",
        "\"source_language\": \"xx-YY-zz\"",
        BothRefuse,
    ),
    (
        "résolution nulle",
        "\"resolution\": [\n        1920,",
        "\"resolution\": [\n        0,",
        BothRefuse,
    ),
    (
        "résolution à trois",
        "\"resolution\": [\n        1920,\n        1080\n      ]",
        "\"resolution\": [\n        1920,\n        1080,\n        1\n      ]",
        BothRefuse,
    ),
    (
        "base de temps nulle",
        "\"time_base\": 48000",
        "\"time_base\": 0",
        BothRefuse,
    ),
    (
        "nature de piste inconnue",
        "\"kind\": \"Video\"",
        "\"kind\": \"Overlay\"",
        BothRefuse,
    ),
    // Le générateur remis en deçà des identifiants portés. Mesuré :
    // `check_invariants` ne porte pas cette règle, `Timeline::validate` la
    // rapporte (`ViolationKind::IdAboveGenerator`). Le schéma ne peut pas
    // mentir sur une règle que le lecteur ne tient pas. SV-337.
    (
        "identifiant au-delà du générateur",
        "\"next\": 11",
        "\"next\": 1",
        BothAccept,
    ),
    (
        "chevauchement de clips",
        "\"position\": \"2/1\",\n            \"source\": {\n              \"duration\": \"3/1\"",
        "\"position\": \"1/1\",\n            \"source\": {\n              \"duration\": \"3/1\"",
        Blind("deux clips qui se chevauchent : une relation entre deux éléments d'un tableau"),
    ),
    // `Clip::enabled` ne porte pas `#[serde(default)]` malgré son air de valeur
    // par défaut, et `required` du schéma le dit aussi : ni plus, ni moins.
    ("clip sans enabled", "\"enabled\": true,\n", "", BothRefuse),
];

/// Le condensé que le projet garni porte, et les deux textes qui s'en écartent.
const HEAD: &str = "\"head\": \"af1349b9f5f9a1a6a0404dea36dcc9499bcb25c9adc112b7cc9a93cae41f3262\"";
const HEAD_63: &str =
    "\"head\": \"af1349b9f5f9a1a6a0404dea36dcc9499bcb25c9adc112b7cc9a93cae41f326\"";
const HEAD_UPPER: &str =
    "\"head\": \"AF1349B9F5F9A1A6A0404DEA36DCC9499BCB25C9ADC112B7CC9A93CAE41F3262\"";

/// Le groupe de liens du projet garni, tel qu'il s'écrit.
const MEMBERS: &str = "\"members\": [\n          1,\n          6\n        ]";

/// Ce qui n'a que le projet garni où mordre : un média, un marqueur, un lien.
pub(super) const ON_RICH: &[Row] = &[
    // `Digest` ne lit qu'une casse : le motif ne doit pas être plus large.
    ("condensé de 63 chiffres", HEAD, HEAD_63, BothRefuse),
    ("condensé en majuscules", HEAD, HEAD_UPPER, BothRefuse),
    (
        "clé de transition quelconque",
        "\"transitions\": {}",
        "\"transitions\": {\"nimporte quoi\": {\"duration\": \"1/2\", \"kind\": \"CrossFade\"}}",
        BothRefuse,
    ),
    (
        "clé de média non numérique",
        "\"2\": {",
        "\"a\": {",
        BothRefuse,
    ),
    // Les deux acceptent, la dernière clé gagnant en silence, alors que
    // `format.rs` promet qu'un texte refuse une clé en double à tout niveau :
    // la promesse ne tient que pour une structure, pas pour une carte. SV-336.
    (
        "clé de transition dupliquée",
        "\"transitions\": {}",
        "\"transitions\": {\"2/1\": {\"duration\": \"1/2\", \"kind\": \"CrossFade\"}, \
         \"2/1\": {\"duration\": \"1/4\", \"kind\": \"CrossFade\"}}",
        BothAccept,
    ),
    // Le `BTreeSet` déduplique en silence : `uniqueItems`, que le derive fait
    // naître, serait plus strict que le lecteur. Mesuré, et éteint par
    // `schema::Members` dans `timeline`.
    (
        "membres de lien dupliqués",
        MEMBERS,
        "\"members\": [\n          1,\n          1,\n          6\n        ]",
        BothAccept,
    ),
    (
        "membres de lien sur une seule piste",
        MEMBERS,
        "\"members\": [\n          1,\n          3\n        ]",
        Blind("deux membres sur une même piste : la piste de chacun est ailleurs"),
    ),
    (
        "membre de lien absent",
        MEMBERS,
        "\"members\": [\n          1,\n          99\n        ]",
        Blind("un membre que la timeline ne porte pas : une intégrité référentielle"),
    ),
    (
        "membre de lien seul",
        MEMBERS,
        "\"members\": [\n          1\n        ]",
        BothRefuse,
    ),
    (
        "doublon de glossaire à la casse",
        "\"source\": \"codec\"",
        "\"source\": \"svAROG\"",
        Blind("un doublon insensible à la casse : une comparaison entre deux entrées"),
    ),
    (
        "taille hors u64",
        "\"size\": 3000000",
        "\"size\": 18446744073709551616",
        Blind("la borne d'un u64 : un entier JSON est de précision arbitraire"),
    ),
    // Les deux acceptent, et c'est le défaut : `MediaFingerprint` est le seul
    // type du fichier sans `deny_unknown_fields`, donc le seul dont l'objet
    // publié reste ouvert, alors que l'ADR 0005 écrit que chaque structure le
    // porte. SV-336.
    (
        "champ inconnu dans une empreinte",
        "\"size\": 3000000",
        "\"algo\": \"blake3\",\n        \"size\": 3000000",
        BothAccept,
    ),
    (
        "empreinte sans taille",
        "\"size\": 3000000,\n",
        "",
        BothRefuse,
    ),
    (
        "marqueur sans note",
        ",\n        \"note\": null",
        "",
        BothAccept,
    ),
];
