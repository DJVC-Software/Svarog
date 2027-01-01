//! Les tests de l'historique lui-même — la profondeur, les refus, ce qui
//! ferme ou non ce qui pouvait se refaire — et les aides que les
//! sous-modules reprennent : le même éditeur, les mêmes clips, et la
//! forme d'une timeline, qui se compare sans le générateur.

use std::num::NonZeroU32;

use crate::clip::Clip;
use crate::color::Rgba;
use crate::error::{Error, HistoryError};
use crate::frame_rate::FrameRate;
use crate::ids::{ClipId, Id, MediaId, TrackId};
use crate::marker::{Marker, MarkerColor, Markers};
use crate::media_ref::MediaRef;
use crate::range::TimeRange;
use crate::ratio::Ratio;
use crate::region::{Region, RegionKind, Regions};
use crate::text_layer::TextLayer;
use crate::text_style::{Align, TextStyle};
use crate::timecode::Timecode;
use crate::timeline::{LinkGroup, TimelineSettings};
use crate::track::{Track, TrackKind};
use crate::transition::{Transition, TransitionKind};

use super::*;

type TestResult = Result<(), Error>;

/// Ce qu'une timeline montre, sans le générateur d'identifiants, qui ne
/// remonte jamais : deux timelines de même forme se lisent, se rendent et
/// s'écrivent pareil, à `ids.next` près.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(super) struct Shape {
    settings: TimelineSettings,
    tracks: Vec<Track>,
    markers: Markers,
    regions: Regions,
    links: Vec<LinkGroup>,
}

pub(super) fn shape(timeline: &Timeline) -> Shape {
    Shape {
        settings: timeline.settings(),
        tracks: timeline.tracks().to_vec(),
        markers: timeline.markers().clone(),
        regions: timeline.regions().clone(),
        links: timeline.link_groups().cloned().collect(),
    }
}

/// 1080p à 25 i/s sur une base de 48 kHz.
pub(super) fn settings() -> Result<TimelineSettings, Error> {
    TimelineSettings::new(
        NonZeroU32::new(48_000).ok_or(Error::ZeroDenominator)?,
        FrameRate::FPS_25,
        (1_920, 1_080),
    )
}

/// Éditeur d'une timeline vide, qui remonte jusqu'à `limit` opérations.
pub(super) fn editor_of(limit: usize) -> Result<Editor, Error> {
    let limit = NonZeroUsize::new(limit).ok_or(Error::ZeroDenominator)?;
    Ok(Editor::new(Timeline::new(settings()?), limit))
}

/// Éditeur d'une timeline vide, cent opérations de profondeur.
pub(super) fn editor() -> Result<Editor, Error> {
    editor_of(100)
}

pub(super) fn seconds(num: i64) -> Result<Timecode, Error> {
    Timecode::new(num, 1)
}

/// `[start, end)` en secondes entières.
pub(super) fn span(start: i64, end: i64) -> Result<TimeRange, Error> {
    TimeRange::between(seconds(start)?, seconds(end)?)
}

/// Ce qui tire les identifiants d'une entité neuve : la timeline nue,
/// que la propriété bâtit avant d'ouvrir l'éditeur, ou l'éditeur.
pub(super) trait Ids {
    fn fresh<T: Id>(&mut self) -> Result<T, Error>;
}

impl Ids for Timeline {
    fn fresh<T: Id>(&mut self) -> Result<T, Error> {
        Self::fresh(self)
    }
}

impl Ids for Editor {
    fn fresh<T: Id>(&mut self) -> Result<T, Error> {
        Self::fresh(self)
    }
}

/// Clip de `seconds` secondes, source depuis zéro, posé à `at` secondes,
/// aux identifiants de `ids`.
pub(super) fn seconds_at(ids: &mut impl Ids, at: i64, seconds: i64) -> Result<Clip, Error> {
    Ok(Clip {
        id: ids.fresh()?,
        media: ids.fresh()?,
        source: TimeRange::new(Timecode::new(0, 1)?, Timecode::new(seconds, 1)?)?,
        position: Timecode::new(at, 1)?,
        speed: Ratio::default(),
        enabled: true,
        volume: crate::Volume::UNITY,
        fade_in: crate::Timecode::ZERO,
        fade_out: crate::Timecode::ZERO,
        pan: crate::Pan::CENTER,
        effects: crate::ClipEffects::NEUTRAL,
        transform: crate::Transform::IDENTITY,
        color: crate::ColorGrade::NEUTRAL,
        motion: crate::Motion::STILL,
        video_effects: crate::VideoEffects::NEUTRAL,
        reverse: false,
        freeze: false,
        extension_effects: Vec::new(),
        stabilization: crate::Stabilization::OFF,
    })
}

/// Calque « Titre » blanc, centré, visible sur `[at, at + duration)`.
pub(super) fn layer(
    ids: &mut impl Ids,
    at: Timecode,
    duration: Timecode,
) -> Result<TextLayer, Error> {
    let style = TextStyle {
        font_family: "DejaVu Sans".to_owned(),
        size_px: 48,
        color: Rgba {
            r: 255,
            g: 255,
            b: 255,
            a: 255,
        },
        outline: None,
        background: None,
        align: Align::Center,
        finish: crate::Finish::default(),
    };
    TextLayer::new(ids.fresh()?, TimeRange::new(at, duration)?, "Titre", style)
}

/// Marqueur rouge « Voix » en `at`.
pub(super) fn marker(ids: &mut impl Ids, at: Timecode) -> Result<Marker, Error> {
    Ok(Marker {
        id: ids.fresh()?,
        at,
        label: "Voix".to_owned(),
        color: MarkerColor::Red,
        note: None,
    })
}

/// Chapitre « Intro » sur `[start, start + duration)`.
pub(super) fn region(
    ids: &mut impl Ids,
    start: Timecode,
    duration: Timecode,
) -> Result<Region, Error> {
    Ok(Region {
        id: ids.fresh()?,
        range: TimeRange::new(start, duration)?,
        label: "Intro".to_owned(),
        kind: RegionKind::Chapter,
    })
}

/// Une piste vidéo et un clip de `seconds` secondes posé à `at` dessus.
pub(super) fn placed(editor: &mut Editor, at: i64, seconds: i64) -> Result<(TrackId, Clip), Error> {
    let track = editor.add_track(TrackKind::Video, "V")?;
    let clip = seconds_at(editor, at, seconds)?;
    editor.add_clip(track, clip.clone())?;
    Ok((track, clip))
}

/// Le média `id`, sonore, de `duration` secondes.
pub(super) fn media(id: MediaId, duration: i64) -> Result<MediaRef, Error> {
    Ok(MediaRef {
        id,
        duration: seconds(duration)?,
        has_video: true,
        audio_channels: 2,
        frame_rate: None,
    })
}

pub(super) fn fade(num: i64, den: u32) -> Result<Transition, Error> {
    Ok(Transition {
        kind: TransitionKind::CrossFade,
        duration: Timecode::new(num, den)?,
    })
}

#[test]
fn undo_and_redo_refuse_on_an_empty_history_and_write_nothing() -> TestResult {
    let mut editor = editor()?;
    let empty = shape(editor.timeline());
    assert_eq!(editor.undo(), Err(HistoryError::NothingToUndo.into()));
    assert_eq!(editor.redo(), Err(HistoryError::NothingToRedo.into()));
    assert_eq!(
        editor.undo().map_err(|error| error.to_string()),
        Err("rien à défaire".to_owned())
    );
    assert_eq!(shape(editor.timeline()), empty);
    editor.add_track(TrackKind::Video, "V1")?;
    editor.undo()?;
    assert_eq!(editor.undo(), Err(HistoryError::NothingToUndo.into()));
    editor.redo()?;
    assert_eq!(editor.redo(), Err(HistoryError::NothingToRedo.into()));
    Ok(())
}

#[test]
fn a_new_operation_closes_what_could_be_redone_and_a_refused_one_does_not() -> TestResult {
    let mut editor = editor()?;
    let (track, clip) = placed(&mut editor, 0, 2)?;
    editor.undo()?;
    assert_eq!(
        editor.add_clip(track, clip.clone()),
        Ok(()),
        "posé à nouveau"
    );
    assert_eq!(editor.redo(), Err(HistoryError::NothingToRedo.into()));
    editor.undo()?;
    assert_eq!(
        editor.add_clip(track, clip.clone()),
        Ok(()),
        "un clip retiré peut se reposer"
    );
    editor.undo()?;
    let unknown: TrackId = editor.fresh()?;
    assert_eq!(
        editor.add_clip(unknown, clip),
        Err(Error::UnknownTrack { track: unknown }),
        "refusé"
    );
    editor.redo()?;
    assert_eq!(
        editor
            .timeline()
            .track(track)
            .map(|track| track.clips().len()),
        Some(1),
        "le refus n'a pas fermé ce qui pouvait se refaire"
    );
    Ok(())
}

#[test]
fn the_history_forgets_the_oldest_operation_beyond_its_depth() -> TestResult {
    let mut editor = editor_of(2)?;
    let (track, first) = placed(&mut editor, 0, 1)?;
    let second = seconds_at(&mut editor, 1, 1)?;
    editor.add_clip(track, second)?;
    let third = seconds_at(&mut editor, 2, 1)?;
    editor.add_clip(track, third)?;
    editor.undo()?;
    editor.undo()?;
    assert_eq!(
        editor.undo(),
        Err(HistoryError::NothingToUndo.into()),
        "deux de profondeur : la pose du premier clip et la piste sont oubliées"
    );
    let kept: Vec<Clip> = editor.timeline().tracks()[0]
        .clips()
        .values()
        .cloned()
        .collect();
    assert_eq!(kept, [first]);
    editor.redo()?;
    editor.redo()?;
    assert_eq!(editor.timeline().tracks()[0].clips().len(), 3);
    Ok(())
}

#[test]
fn redo_replays_under_the_same_identifiers_and_fresh_ones_are_never_reused() -> TestResult {
    let mut editor = editor()?;
    let (track, whole) = placed(&mut editor, 0, 4)?;
    let (left, right) = editor.split(track, seconds(2)?)?;
    assert_eq!(left, whole.id);
    let split = shape(editor.timeline());
    editor.undo()?;
    let drawn: ClipId = editor.fresh()?;
    assert!(
        drawn > right,
        "tiré après la moitié droite, jamais à sa place"
    );
    editor.redo()?;
    assert_eq!(
        shape(editor.timeline()),
        split,
        "la moitié droite garde son identifiant"
    );
    assert_eq!(editor.remove_clip(right).map(|clip| clip.id), Some(right));
    Ok(())
}
