//! L'index des pistes de sous-titres, que le schéma 2 a ajouté au fichier.
//!
//! Les règles sont celles que `crates/project/src/subtitles.rs` tient en
//! relecture : ni langue ni chemin dans une piste, une police de hauteur non
//! nulle, deux modes et pas un de plus, deux graphies d'une même étiquette
//! refusées. Chacune est jugée ici par les deux juges, comme les autres régions
//! du fichier dans `tables.rs`.

use super::{Row, Verdict};

use Verdict::{Blind, BothAccept, BothRefuse};

/// La piste française du projet de référence, telle qu'elle s'écrit.
const FR: &str = "\"fr\": {\n      \"mode\": \"Sidecar\"\n    },";

/// La même piste sous une autre graphie de la même étiquette, puis elle-même.
const FR_TWICE: &str = "\"FR\": {\n      \"mode\": \"Sidecar\"\n    },\n    \
                        \"fr\": {\n      \"mode\": \"Sidecar\"\n    },";

/// Ce que l'index des sous-titres admet, sur le projet de référence.
pub(super) const ON_SUBTITLES: &[Row] = &[
    (
        "langue de sous-titres en majuscules",
        "\"fr\": {",
        "\"FR\": {",
        BothAccept,
    ),
    (
        "langue de sous-titres invalide",
        "\"fr\": {",
        "\"xx-YY-zz\": {",
        BothRefuse,
    ),
    (
        "langue de sous-titres en deux graphies",
        FR,
        FR_TWICE,
        Blind("deux clés que seule la remise en forme confond : une comparaison entre deux clés"),
    ),
    (
        "piste de sous-titres qui nomme sa langue",
        "\"mode\": \"Sidecar\"",
        "\"language\": \"fr\",\n      \"mode\": \"Sidecar\"",
        BothRefuse,
    ),
    (
        "piste de sous-titres qui nomme son chemin",
        "\"mode\": \"Sidecar\"",
        "\"mode\": \"Sidecar\",\n      \"path\": \"fr.srt\"",
        BothRefuse,
    ),
    (
        "mode de sous-titres inconnu",
        "\"mode\": \"Sidecar\"",
        "\"mode\": \"Embedded\"",
        BothRefuse,
    ),
    (
        "police de hauteur nulle",
        "\"size\": 48",
        "\"size\": 0",
        BothRefuse,
    ),
];
