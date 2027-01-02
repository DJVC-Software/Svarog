//! Les filtres ffmpeg qu'un effet d'extension peut poser, et les noms
//! d'options qu'il peut leur donner.
//!
//! **Une liste blanche, par nature du flux.** Chaque filtre retenu prend
//! une image et en rend une à la même heure, ou un son et en rend un,
//! sans ouvrir aucun fichier ni aucune connexion : `movie`,
//! `amovie`, `sendcmd`, `zmq`, `azmq`, `lut3d`, `subtitles`, `drawtext`
//! (`textfile`), `curves` (`psfile`, `plot`), `frei0r` et `ladspa` (qui
//! chargent une bibliothèque) n'y sont pas, ni ce qui coupe ou déplace
//! l'image (`setpts`, `trim`). Une option dont le nom dit `file` est
//! refusée même sur un filtre admis : la liste est une garde de plus.
//!
//! **Le son peut changer de hauteur** (SV-548) : `asetrate` (un entier,
//! la fréquence annoncée) et `atempo` (un réel, la cadence) ne lisent,
//! n'écrivent ni n'exécutent rien. Ils changent la durée du son, comme la
//! queue d'`aecho` ou de `chorus` : le compilateur rend au son sa forme et
//! la longueur de son clip après les effets d'extension
//! (`compile/added.rs`).
//!
//! **Une exception, tenue court** (SV-541) : `arnndn` lit un modèle, son
//! option `model`. Il n'est admis que si cette option est remplie par un
//! paramètre `file`, un fichier du paquet que Svarog résout lui-même
//! (`file.rs`) ; son alias `m`, qui la contournerait, et toute option
//! autre que `mix` sont refusés (`definition.rs`).
//!
//! Vérifié sur ffmpeg 9.0.3 : chaque nom existe (`ffmpeg -filters`), et
//! aucun n'a d'option qui nomme un fichier (`ffmpeg -h filter=<nom>`),
//! hors de l'exception ci-dessus.

use super::EffectKind;

/// Les filtres d'image admis.
const VIDEO: &[&str] = &[
    "avgblur",
    "boxblur",
    "chromashift",
    "colorbalance",
    "colorchannelmixer",
    "colorize",
    "colortemperature",
    "deband",
    "drawbox",
    "edgedetect",
    "eq",
    "exposure",
    "gblur",
    "gradfun",
    "hflip",
    "hue",
    "lutrgb",
    "lutyuv",
    "negate",
    "noise",
    "rgbashift",
    "unsharp",
    "vflip",
    "vibrance",
    "vignette",
];

/// Les filtres de son admis.
const AUDIO: &[&str] = &[
    "acompressor",
    "acrusher",
    "aecho",
    "alimiter",
    "anlmdn",
    "aphaser",
    "arnndn",
    "asetrate",
    "atempo",
    "bandpass",
    "bandreject",
    "bass",
    "chorus",
    "crystalizer",
    "deesser",
    "dynaudnorm",
    "equalizer",
    "extrastereo",
    "flanger",
    "highpass",
    "lowpass",
    "stereowiden",
    "treble",
    "tremolo",
    "vibrato",
    "volume",
];

/// Les filtres qui lisent un fichier : le nom de l'option qui le nomme,
/// remplie par un paramètre `file` seulement, et les autres options
/// admises. Toute autre option d'un tel filtre est refusée.
const FILED: &[(&str, &str, &[&str])] = &[("arnndn", "model", &["mix"])];

/// Le plus long nom d'option admis.
const KEY_MAX: usize = 32;

/// Vrai si le filtre `name` est admis sur un flux de nature `kind`.
pub(super) fn allowed(kind: EffectKind, name: &str) -> bool {
    match kind {
        EffectKind::Video => VIDEO.contains(&name),
        EffectKind::Audio => AUDIO.contains(&name),
    }
}

/// Si le filtre `name` lit un fichier : l'option qui le nomme, et les
/// autres options admises.
pub(super) fn filed(name: &str) -> Option<(&'static str, &'static [&'static str])> {
    FILED
        .iter()
        .find(|(filter, ..)| *filter == name)
        .map(|(_, option, others)| (*option, *others))
}

/// Vrai si `key` peut nommer une option : `[a-z0-9_]`, 32 caractères au
/// plus, sans `file`.
pub(super) fn key_allowed(key: &str) -> bool {
    let shaped = |c: char| c.is_ascii_lowercase() || c.is_ascii_digit() || c == '_';
    !key.is_empty() && key.len() <= KEY_MAX && key.chars().all(shaped) && !key.contains("file")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_filter_that_opens_a_file_or_the_network_is_not_admitted() {
        for name in [
            "movie",
            "amovie",
            "sendcmd",
            "asendcmd",
            "zmq",
            "azmq",
            "lut3d",
            "subtitles",
            "drawtext",
            "curves",
            "frei0r",
            "ladspa",
            "lv2",
        ] {
            assert!(!allowed(EffectKind::Video, name), "{name}");
            assert!(!allowed(EffectKind::Audio, name), "{name}");
        }
    }

    #[test]
    fn a_filter_is_admitted_on_its_own_kind_of_stream_only() {
        assert!(allowed(EffectKind::Video, "noise"));
        assert!(!allowed(EffectKind::Audio, "noise"));
        assert!(allowed(EffectKind::Audio, "aecho"));
        assert!(!allowed(EffectKind::Video, "aecho"));
        assert!(!allowed(EffectKind::Video, "arnndn"));
    }

    #[test]
    fn the_pitch_filters_are_admitted_on_sound_only() {
        for name in ["asetrate", "atempo"] {
            assert!(allowed(EffectKind::Audio, name), "{name}");
            assert!(!allowed(EffectKind::Video, name), "{name}");
            assert!(filed(name).is_none(), "{name} ne lit aucun fichier");
        }
        for name in ["rubberband", "aresample", "asetpts", "atrim", "aloop"] {
            assert!(!allowed(EffectKind::Audio, name), "{name}");
        }
    }

    #[test]
    fn an_option_naming_a_file_or_badly_shaped_is_refused() {
        assert!(key_allowed("c0s"));
        for key in ["file", "textfile", "stats_file", "", "a-b", "A", "x=y"] {
            assert!(!key_allowed(key), "{key}");
        }
    }
}
