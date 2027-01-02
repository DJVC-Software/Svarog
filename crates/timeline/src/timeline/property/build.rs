//! La timeline de départ que `draws` a tirée, bâtie : les médias au
//! catalogue ; chaque piste avec ses clips bout à bout — un fondu sur
//! chaque coupe où il tient — ou ses calques ; et l'éditeur qui la porte,
//! qui n'a encore rien à défaire.

use std::num::NonZeroUsize;

use crate::catalog::MediaCatalog;
use crate::clip::Clip;
use crate::editor::Editor;
use crate::error::Error;
use crate::ids::{ClipId, MediaId, TrackId};
use crate::media_ref::MediaRef;
use crate::range::TimeRange;
use crate::ratio::Ratio;
use crate::timecode::Timecode;
use crate::timeline::Timeline;
use crate::timeline::property::draws::{NewClip, Setup, TrackDraw};
use crate::timeline::tests::{seconds, timeline};
use crate::track::TrackKind;
use crate::track::tests::layer_on;
use crate::transition::{Transition, TransitionKind};

/// Les médias du catalogue, par rang de tirage pour les clips neufs et
/// par identifiant pour les opérations qui bornent une source.
pub(super) struct Library {
    refs: Vec<MediaRef>,
    pub(super) catalog: MediaCatalog,
}

impl NewClip {
    /// Le clip que `self` décrit, sous `id`, posé à zéro : c'est
    /// l'opération qui le place.
    pub(super) fn clip(self, id: ClipId, library: &Library) -> Result<Clip, Error> {
        let media = &library.refs[self.media % library.refs.len()];
        let source = TimeRange::new(seconds(self.start)?, seconds(self.seconds)?)?;
        let mut clip = Clip::new(id, media, source, seconds(0)?)?;
        clip.speed = Ratio::new(self.speed.0, self.speed.1)?;
        Ok(clip)
    }
}

/// Le média `id`, sonore et avec image, de `duration` secondes : il se
/// joue sur toute piste vidéo ou audio.
fn media(id: MediaId, duration: i64) -> Result<MediaRef, Error> {
    Ok(MediaRef {
        id,
        duration: seconds(duration)?,
        has_video: true,
        audio_channels: 2,
        frame_rate: None,
    })
}

/// Le fondu d'un quart de seconde que la timeline de départ et
/// l'opération posent.
pub(super) fn fade() -> Result<Transition, Error> {
    Ok(Transition {
        kind: TransitionKind::CrossFade,
        duration: Timecode::new(1, 4)?,
    })
}

/// Les calques bout à bout, chacun après son écart.
fn tile_layers(
    timeline: &mut Timeline,
    track: TrackId,
    layers: &[(i64, i64)],
) -> Result<(), Error> {
    let mut position = seconds(0)?;
    for &(gap, duration) in layers {
        let start = position.checked_add(seconds(gap)?)?;
        let layer = layer_on(
            timeline.fresh()?,
            TimeRange::new(start, seconds(duration)?)?,
        )?;
        position = layer.range.end();
        timeline
            .track_mut(track)
            .ok_or(Error::UnknownTrack { track })?
            .add_layer(layer)?;
    }
    Ok(())
}

/// Un fondu sur chaque coupe où il tient.
fn fade_cuts(timeline: &mut Timeline, track: TrackId, cuts: &[Timecode]) -> Result<(), Error> {
    let fade = fade()?;
    let track = timeline
        .track_mut(track)
        .ok_or(Error::UnknownTrack { track })?;
    for &cut in cuts {
        match track.set_transition(cut, fade.clone()) {
            // Une seconde de source à vitesse 24000/1001 dure 1001/24000 s :
            // le fondu n'y tient pas, la coupe reste sèche.
            Ok(_) | Err(Error::TransitionTooLong { .. }) => {}
            Err(other) => return Err(other),
        }
    }
    Ok(())
}

/// Une piste neuve de `draw` : ses calques si elle est texte, sinon ses
/// clips bout à bout, chacun après son écart, et un fondu sur chaque
/// coupe avec `fades`.
fn build(timeline: &mut Timeline, library: &Library, draw: &TrackDraw) -> Result<(), Error> {
    let track = timeline.add_track(draw.kind, "piste")?;
    if draw.kind == TrackKind::Text {
        return tile_layers(timeline, track, &draw.layers);
    }
    let mut position = seconds(0)?;
    let mut cuts = Vec::new();
    for (rank, &(gap, spec)) in draw.spans.iter().enumerate() {
        let mut clip = spec.clip(timeline.fresh()?, library)?;
        clip.position = position.checked_add(seconds(gap)?)?;
        timeline.add_clip(track, clip.clone())?;
        // Une coupe est la fin d'un clip : le premier, même à zéro, n'en
        // suit aucun.
        if rank > 0 && gap == 0 && draw.fades {
            cuts.push(clip.position);
        }
        position = clip.timeline_range()?.end();
    }
    fade_cuts(timeline, track, &cuts)
}

/// L'éditeur de la timeline de `setup`, qui n'a encore rien à défaire,
/// et ses médias.
pub(super) fn assemble(setup: &Setup) -> Result<(Editor, Library), Error> {
    let mut timeline = timeline()?;
    let mut refs = Vec::with_capacity(setup.media.len());
    for &duration in &setup.media {
        refs.push(media(timeline.fresh()?, duration)?);
    }
    let library = Library {
        catalog: refs.iter().copied().collect(),
        refs,
    };
    for track in &setup.tracks {
        build(&mut timeline, &library, track)?;
    }
    timeline.check_invariants()?;
    // Huit opérations au plus : l'historique n'oublie jamais rien.
    let limit = NonZeroUsize::new(1_000).ok_or(Error::ZeroDenominator)?;
    Ok((Editor::new(timeline, limit), library))
}
