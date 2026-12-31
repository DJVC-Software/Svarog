//! Les gestes d'une vidéo (SV-464) lus dans le texte de son `.svarog` :
//! ce montage ramené à ce que les gestes lisent, puis décrit par les
//! règles du domaine ([`svarog_timeline::Gestures`]), celles que la
//! fenêtre applique à la timeline ouverte.

use serde_json::Value;
use svarog_timeline::{Gestures, MomentKind, Timecode, is_music_track, is_voice_track};

use super::opening::{name, spans, timecode};
use super::{clips, enabled, kind, layers};

/// Les gestes que montrent les pistes `tracks`, en secondes depuis le
/// début de la vidéo.
pub(super) fn moments(tracks: &[Value]) -> Vec<(f64, MomentKind)> {
    let starts = |wanted: fn(&Value) -> bool| -> Vec<Timecode> {
        (tracks.iter())
            .filter(|track| wanted(track))
            .flat_map(|track| clips(track).filter(|clip| enabled(clip)))
            .filter_map(|clip| timecode(&clip["position"]))
            .collect()
    };
    let texts = (tracks.iter())
        .filter(|track| kind(track) == "Text")
        .flat_map(layers)
        .filter_map(|layer| timecode(&layer["range"]["start"]))
        .collect();
    let cues: Vec<(Timecode, Timecode)> = (tracks.iter())
        .filter(|track| kind(track) == "Subtitle")
        .flat_map(spans)
        .collect();
    let voices = (tracks.iter())
        .filter(|track| kind(track) == "Audio" && is_voice_track(name(track)))
        .flat_map(spans)
        .collect();
    let gestures = Gestures {
        shots: starts(|track| kind(track) == "Video"),
        texts,
        music: starts(|track| kind(track) == "Audio" && is_music_track(name(track))),
        speech: if cues.is_empty() { voices } else { cues },
    };
    (gestures.moments().into_iter())
        .map(|moment| (seconds(moment.at), moment.kind))
        .collect()
}

/// `at` en secondes, pour les statistiques et l'affichage seulement.
#[expect(
    clippy::cast_precision_loss,
    reason = "un instant de vidéo tient dans un f64"
)]
fn seconds(at: Timecode) -> f64 {
    at.num() as f64 / f64::from(at.den().get())
}
