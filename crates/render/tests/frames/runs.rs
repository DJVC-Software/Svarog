//! Les fixtures de piste que les épreuves de trames montent.
//!
//! Deux formes, et elles ne se recouvrent pas : [`tiled`] pave une piste
//! de trous et de morceaux **alternés**, ce que mesurent le critère de
//! SV-266 et `frames/residue.rs` ; [`run_of`] pose une suite de pièces
//! **contiguës et identiques**, la seule façon d'écrire des pièces qui se
//! suivent sans rien entre elles.

use svarog_media::MediaIndex;
use svarog_timeline::{Clip, FrameRate, MediaId, TimeRange, Timecode, Timeline, TrackKind};

use super::{settings, settings_at};

/// Une fixture montée, ou ce qui l'a empêchée.
type Built = Result<Timeline, Box<dyn std::error::Error>>;

/// Une piste vidéo pavée de `frames.0` trous et `frames.1` morceaux, en
/// trames de la timeline, alternés, le trou d'abord ; chaque morceau lit
/// sa source depuis `starts[k]`.
pub fn tiled(
    index: &MediaIndex,
    media: MediaId,
    starts: &[Timecode],
    frames: (&[i64], &[i64]),
) -> Built {
    let mut timeline = Timeline::new(settings()?);
    let track = timeline.add_track(TrackKind::Video, "V1")?;
    let media = index.media_ref(media).ok_or("média absent de l'index")?;
    let mut position = Timecode::ZERO;
    for (rank, &span) in frames.1.iter().enumerate() {
        let gap = Timecode::from_frames(frames.0[rank], FrameRate::FPS_25)?;
        position = position.checked_add(gap)?;
        let span = Timecode::from_frames(span, FrameRate::FPS_25)?;
        let source = TimeRange::new(starts[rank], span)?;
        let clip = Clip::new(timeline.fresh()?, &media, source, position)?;
        timeline.add_clip(track, clip.clone())?;
        position = clip.timeline_range()?.end();
    }
    timeline.check_invariants()?;
    Ok(timeline)
}

/// La forme d'une suite de pièces contiguës et identiques.
pub struct Shape {
    /// La cadence de la timeline.
    pub rate: FrameRate,
    /// Les trames de timeline que chaque pièce occupe.
    pub span: i64,
    /// Combien de pièces se suivent.
    pub count: i64,
    /// Vrai pour une piste **muette**, dont chaque pièce devient un trou :
    /// une piste muette n'a pas de clip pour le compilateur
    /// (`compile/track.rs`) et ses pièces deviennent du noir
    /// (`compile/gap.rs`). C'est la seule façon d'écrire une suite de
    /// trous **qui se suivent** — un trou entre deux clips demanderait un
    /// clip entre deux trous.
    pub muted: bool,
}

/// Une piste vidéo de `shape.count` pièces contiguës de `shape.span`
/// trames chacune, à la cadence `shape.rate`.
///
/// Chaque pièce lit sa source une pièce plus loin que la précédente : un
/// montage dont toutes les branches liraient le même instant ne
/// distinguerait pas une trame déplacée d'une trame clonée.
pub fn run_of(index: &MediaIndex, media: MediaId, shape: &Shape) -> Built {
    let mut timeline = Timeline::new(settings_at(shape.rate)?);
    let track = timeline.add_track(TrackKind::Video, "V1")?;
    let media = index.media_ref(media).ok_or("média absent de l'index")?;
    let span = Timecode::from_frames(shape.span, shape.rate)?;
    let mut position = Timecode::ZERO;
    for rank in 0..shape.count {
        let start = Timecode::from_frames(rank * shape.span, shape.rate)?;
        let source = TimeRange::new(start, span)?;
        let clip = Clip::new(timeline.fresh()?, &media, source, position)?;
        timeline.add_clip(track, clip.clone())?;
        position = clip.timeline_range()?.end();
    }
    timeline.track_mut(track).ok_or("piste absente")?.muted = shape.muted;
    timeline.check_invariants()?;
    Ok(timeline)
}
