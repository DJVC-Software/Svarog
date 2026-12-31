//! Le brouillon décrit comme Diffusion décrit une vidéo publiée depuis
//! Svarog (`crates/review/src/insight/project.rs`) : sa durée, sa cadence
//! des coupes (clips actifs des pistes vidéo), ses sous-titres (une
//! langue attachée ou une piste de sous-titres qui porte quelque chose),
//! sa musique (une piste son nommée « musi… », « music… » ou « bgm » qui
//! porte un clip), sa série (le dossier du projet), son ouverture par
//! les règles mêmes de Diffusion (`svarog_timeline::Opening`, SV-480).
//! Et, pour chaque levier, l'endroit du montage où le changer.

use std::path::Path;

use svarog_project::ProjectService;
use svarog_timeline::{ClipId, Opening, Timecode, Track, TrackId, TrackKind};

use crate::error::ToolError;

/// Ce que le brouillon porte.
pub(super) struct Draft {
    pub(super) seconds: f64,
    pub(super) cuts: f64,
    pub(super) subtitles: bool,
    pub(super) music: bool,
    pub(super) series: Option<String>,
    /// Les trois premières secondes.
    pub(super) opening: Opening,
    /// La fin de la timeline.
    pub(super) end: Timecode,
    pub(super) pictures: Vec<TrackId>,
    pub(super) captions: Vec<TrackId>,
    pub(super) scores: Vec<TrackId>,
    pub(super) score_clips: Vec<ClipId>,
}

/// Le brouillon du projet ouvert de `service`.
///
/// # Errors
///
/// `no_project` sans projet ouvert ; `overflow` si la fin d'un clip de
/// voix sort de l'étendue des instants.
pub(super) fn draft(service: &ProjectService) -> Result<Draft, ToolError> {
    let editor = service.editor()?;
    let timeline = editor.timeline();
    let end = timeline.duration();
    let seconds = decimal(end);
    let tracks = timeline.tracks();
    let cuts = cadence(tracks, seconds);
    let of = |kind: TrackKind, named: fn(&str) -> bool| -> Vec<TrackId> {
        (tracks.iter())
            .filter(|track| track.kind() == kind && named(&track.name.to_lowercase()))
            .filter(|track| !track.clips().is_empty() || track.layers().next().is_some())
            .map(Track::id)
            .collect()
    };
    let pictures = of(TrackKind::Video, |_| true);
    let captions = of(TrackKind::Subtitle, |_| true);
    let scores = of(TrackKind::Audio, |name| {
        ["musi", "music", "bgm"]
            .iter()
            .any(|word| name.contains(word))
    });
    let score_clips = (tracks.iter())
        .filter(|track| scores.contains(&track.id()))
        .flat_map(|track| track.clips().values().map(|clip| clip.id))
        .collect();
    Ok(Draft {
        seconds,
        cuts,
        subtitles: !captions.is_empty() || !service.subtitle_languages()?.is_empty(),
        music: !scores.is_empty(),
        series: series(service.path()?),
        opening: Opening::of(timeline)?,
        end,
        pictures,
        captions,
        scores,
        score_clips,
    })
}

/// Les coupes par minute : les clips actifs des pistes vidéo, moins un.
fn cadence(tracks: &[Track], seconds: f64) -> f64 {
    let shots = (tracks.iter())
        .filter(|track| track.kind() == TrackKind::Video)
        .flat_map(|track| track.clips().values().filter(|clip| clip.enabled))
        .count();
    let minutes = seconds / 60.0;
    if minutes > 0.0 {
        f64::from(u32::try_from(shots.saturating_sub(1)).unwrap_or(u32::MAX)) / minutes
    } else {
        0.0
    }
}

/// La série d'un projet : le nom de son dossier.
fn series(project: &Path) -> Option<String> {
    let folder = project.parent()?.file_name()?;
    Some(folder.to_string_lossy().into_owned())
}

/// `at` en secondes, pour la comparer aux bornes des tranches.
#[expect(
    clippy::cast_precision_loss,
    reason = "une durée de montage en secondes tient sans perte utile dans un f64"
)]
fn decimal(at: Timecode) -> f64 {
    at.num() as f64 / f64::from(at.den().get())
}
