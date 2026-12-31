//! L'ouverture d'une vidéo (SV-435, SV-460) lue dans le texte de son
//! `.svarog` : ce montage ramené à ce que l'ouverture lit, puis décrit
//! par les règles que le serveur applique au brouillon
//! ([`svarog_timeline::Glimpse`], SV-480).

use serde_json::Value;
use svarog_timeline::{Glimpse, Opening, Timecode, is_voice_track};

use super::{clips, enabled, kind, layers};

/// L'ouverture que montrent les pistes `tracks`.
pub(super) fn opening(tracks: &[Value]) -> Opening {
    let texts = (tracks.iter())
        .filter(|track| matches!(kind(track), "Text" | "Subtitle"))
        .flat_map(layers)
        .filter_map(|layer| {
            let start = timecode(&layer["range"]["start"])?;
            let text = layer["content"]
                .as_str()
                .or_else(|| layer["text"].as_str())?;
            Some((start, text))
        })
        .collect();
    let voices: Vec<&Value> = (tracks.iter())
        .filter(|track| kind(track) == "Audio" && is_voice_track(name(track)))
        .collect();
    let shots = (tracks.iter())
        .filter(|track| kind(track) == "Video")
        .flat_map(|track| clips(track).filter(|clip| enabled(clip)))
        .filter_map(|clip| timecode(&clip["position"]))
        .collect();
    Glimpse {
        texts,
        voices: (!voices.is_empty())
            .then(|| voices.iter().flat_map(|track| spans(track)).collect()),
        shots,
    }
    .opening()
}

/// Les clips actifs et les calques d'une piste : début et durée.
pub(super) fn spans(track: &Value) -> Vec<(Timecode, Timecode)> {
    let clips = clips(track)
        .filter(|clip| enabled(clip))
        .filter_map(|clip| {
            Some((
                timecode(&clip["position"])?,
                timecode(&clip["source"]["duration"])?,
            ))
        });
    let layers = layers(track).filter_map(|layer| {
        Some((
            timecode(&layer["range"]["start"])?,
            timecode(&layer["range"]["duration"])?,
        ))
    });
    clips.chain(layers).collect()
}

/// Le nom d'une piste, tel qu'écrit.
pub(super) fn name(track: &Value) -> &str {
    track["name"].as_str().unwrap_or_default()
}

/// Un temps rationnel `"num/den"`, ou un entier de secondes.
pub(super) fn timecode(value: &Value) -> Option<Timecode> {
    let text = value.as_str()?;
    let (num, den) = text.split_once('/').unwrap_or((text, "1"));
    let (num, den) = (num.trim().parse().ok()?, den.trim().parse().ok()?);
    Timecode::new(num, den).ok()
}
