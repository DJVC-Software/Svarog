//! Les pistes qu'un rendu tait, et celles qu'il écrit à part (SV-484).
//!
//! **Un nom ou un identifiant**, comme `timeline_inspect` les rend : la
//! forme décimale d'un identifiant de piste est lue d'abord, puis le nom
//! exact. Un nom que deux pistes portent ne choisit pas pour l'agent ;
//! comme un nom inconnu, il est refusé par `unknown_mute_track`, dont
//! `details.tracks` liste les pistes de son, leur identifiant, leur nom
//! et leur nature : de quoi corriger l'appel sans relire la timeline.
//!
//! Seules les pistes qui portent du son se taisent : vidéo et audio. Une
//! piste de texte nommée est une piste qu'on ne peut pas taire, refusée
//! de même.

use std::path::{Path, PathBuf};

use serde_json::{Value, json};
use svarog_media::MediaIndex;
use svarog_render::Stem;
use svarog_timeline::{Timeline, Track, TrackId, TrackKind};

use crate::error::adapter::UNKNOWN_MUTE_TRACK;
use crate::error::{ToolError, text, tool_error};

/// Les pistes que `named` désigne dans `timeline`, sans doublon, dans
/// l'ordre de l'appel ; `parameter` est le champ qui les porte.
///
/// # Errors
///
/// `unknown_mute_track` pour un nom ou un identifiant qu'aucune piste de
/// son ne porte, ou un nom que plusieurs portent.
pub(super) fn resolve(
    timeline: &Timeline,
    named: &[String],
    parameter: &str,
) -> Result<Vec<TrackId>, ToolError> {
    let mut silenced = Vec::with_capacity(named.len());
    for name in named {
        let track = one(timeline, name).ok_or_else(|| unknown(timeline, name, parameter))?;
        if !silenced.contains(&track) {
            silenced.push(track);
        }
    }
    Ok(silenced)
}

/// La seule piste de son que `name` désigne, par identifiant puis par nom.
fn one(timeline: &Timeline, name: &str) -> Option<TrackId> {
    let sounding = || timeline.tracks().iter().filter(|track| sounds(track));
    let by_id = sounding().find(|track| text(track.id()).as_str() == Some(name));
    if let Some(track) = by_id {
        return Some(track.id());
    }
    let mut by_name = sounding().filter(|track| track.name == name);
    match (by_name.next(), by_name.next()) {
        (Some(track), None) => Some(track.id()),
        _ => None,
    }
}

/// Le refus d'un `name` qui ne désigne pas une seule piste de son.
fn unknown(timeline: &Timeline, name: &str, parameter: &str) -> ToolError {
    let tracks: Vec<Value> = timeline
        .tracks()
        .iter()
        .filter(|track| sounds(track))
        .map(|track| {
            json!({ "track_id": text(track.id()), "name": track.name, "kind": kind(track.kind()) })
        })
        .collect();
    tool_error(
        UNKNOWN_MUTE_TRACK,
        format!("« {name} » ne désigne aucune piste de son, ou en désigne plusieurs"),
    )
    .with_details(json!({ "parameter": parameter, "name": name, "tracks": tracks }))
}

/// Vrai si `track` est d'une nature qui porte du son.
fn sounds(track: &Track) -> bool {
    matches!(track.kind(), TrackKind::Video | TrackKind::Audio)
}

/// La nature d'une piste de son, comme `timeline_inspect` l'écrit.
const fn kind(kind: TrackKind) -> &'static str {
    match kind {
        TrackKind::Video => "video",
        TrackKind::Audio => "audio",
        TrackKind::Subtitle => "subtitle",
        TrackKind::Text => "text",
    }
}

/// Une piste séparée par piste qu'on entend, qui sonne et part au rendu
/// — une piste guide n'en a pas (SV-485) —, hors de `silenced`, chacune
/// nommée d'après `output` : `<sortie>.stem.<piste>.wav`.
pub(super) fn stems(
    timeline: &Timeline,
    media: &MediaIndex,
    output: &Path,
    silenced: &[TrackId],
) -> Vec<Stem> {
    let mut stems: Vec<Stem> = Vec::new();
    for track in timeline.tracks() {
        let sounding = track.clips().values().any(|clip| {
            clip.enabled
                && media
                    .media_ref(clip.media)
                    .is_some_and(|known| known.audio_channels > 0)
        });
        if !sounding || !timeline.exported(track) || silenced.contains(&track.id()) {
            continue;
        }
        let mut path = stem_path(output, &slug(&track.name));
        if stems.iter().any(|stem| stem.path == path) {
            let id = text(track.id());
            path = stem_path(
                output,
                &format!("{}_{}", slug(&track.name), id.as_str().unwrap_or("")),
            );
        }
        stems.push(Stem {
            track: track.id(),
            path,
        });
    }
    stems
}

/// `<dossier>/<nom sans extension>.stem.<piste>.wav`.
fn stem_path(output: &Path, track: &str) -> PathBuf {
    let base = output
        .file_stem()
        .map(|stem| stem.to_string_lossy().into_owned())
        .unwrap_or_default();
    output.with_file_name(format!("{base}.stem.{track}.wav"))
}

/// Le nom d'une piste en minuscules, ce qui n'est ni lettre ni chiffre en
/// un seul `_` : un nom de fichier sur tout système ; `piste` s'il ne reste rien.
fn slug(name: &str) -> String {
    let mut written = String::with_capacity(name.len());
    for letter in name.chars().flat_map(char::to_lowercase) {
        if letter.is_alphanumeric() {
            written.push(letter);
        } else if !written.ends_with('_') {
            written.push('_');
        }
    }
    let trimmed = written.trim_matches('_');
    if trimmed.is_empty() {
        "piste".to_owned()
    } else {
        trimmed.to_owned()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_stem_is_named_after_the_output_and_its_track() {
        let output = Path::new("/épisodes/ep12.mp4");
        assert_eq!(
            stem_path(output, &slug("Musique / Fond")),
            Path::new("/épisodes/ep12.stem.musique_fond.wav")
        );
        assert_eq!(slug("  !! "), "piste");
        assert_eq!(slug("Voix FR"), "voix_fr");
    }
}
