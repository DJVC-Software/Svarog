//! Les filtres ffmpeg qu'un effet d'extension peut poser, et les noms
//! d'options qu'il peut leur donner.
//!
//! **Une liste blanche, par nature du flux.** Chaque filtre retenu prend
//! une image et en rend une de même durée, ou un son et en rend un de
//! même durée, sans ouvrir aucun fichier ni aucune connexion : `movie`,
//! `amovie`, `sendcmd`, `zmq`, `azmq`, `lut3d`, `subtitles`, `drawtext`
//! (`textfile`), `curves` (`psfile`, `plot`), `frei0r` et `ladspa` (qui
//! chargent une bibliothèque) n'y sont pas, ni ce qui change la durée
//! (`atempo`, `setpts`, `trim`). Une option dont le nom dit `file` est
//! refusée même sur un filtre admis : la liste est une garde de plus.
//!
//! Vérifié sur ffmpeg 9.0.3 : chaque nom existe (`ffmpeg -filters`), et
//! aucun n'a d'option qui nomme un fichier (`ffmpeg -h filter=<nom>`).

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
    "aphaser",
    "bandpass",
    "bandreject",
    "bass",
    "chorus",
    "crystalizer",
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

/// Le plus long nom d'option admis.
const KEY_MAX: usize = 32;

/// Vrai si le filtre `name` est admis sur un flux de nature `kind`.
pub(super) fn allowed(kind: EffectKind, name: &str) -> bool {
    match kind {
        EffectKind::Video => VIDEO.contains(&name),
        EffectKind::Audio => AUDIO.contains(&name),
    }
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
    }

    #[test]
    fn an_option_naming_a_file_or_badly_shaped_is_refused() {
        assert!(key_allowed("c0s"));
        for key in ["file", "textfile", "stats_file", "", "a-b", "A", "x=y"] {
            assert!(!key_allowed(key), "{key}");
        }
    }
}
