//! La règle de la trame : ce qu'elle laisse passer, ce qu'elle refuse, et
//! ce qu'un refus laisse derrière lui.

use crate::catalog::MediaCatalog;
use crate::clip::Clip;
use crate::ids::{ClipId, TrackId};
use crate::media_ref::MediaRef;
use crate::range::TimeRange;
use crate::ratio::Ratio;
use crate::timeline::tests::{placed, seconds_at, text_layer, timeline};
use crate::timeline::{Insertion, Move, Trim, TrimMode};
use crate::track::TrackKind;
use crate::trim::Edge;

use super::*;

mod guards;

type TestResult = Result<(), Error>;

/// Le refus qu'une borne hors trame vaut à 25 i/s.
fn off(at: (i64, u32), frame: (i64, u32)) -> Result<Error, Error> {
    Ok(GridError::OffFrame {
        at: Timecode::new(at.0, at.1)?,
        frame: Timecode::new(frame.0, frame.1)?,
        rate: FrameRate::FPS_25,
    }
    .into())
}

#[test]
fn a_boundary_on_the_frame_passes_and_one_between_two_names_the_frame_before() -> TestResult {
    let timeline = timeline()?;
    // 25 i/s : la trame dure 1/25 s, et 8/25 s est la huitième.
    timeline.on_grid(Timecode::new(8, 25)?)?;
    timeline.on_grid(Timecode::ZERO)?;
    let refused = timeline.on_grid(Timecode::new(1, 3)?);
    assert_eq!(refused, Err(off((1, 3), (8, 25))?));
    assert_eq!(
        refused.map_err(|error| error.to_string()),
        Err("1/3 s hors trame : trame précédente 8/25 s à 25/1 i/s".to_owned())
    );
    Ok(())
}

#[test]
fn a_half_second_is_off_the_frame_at_twenty_five_frames_a_second() -> TestResult {
    // Mesuré sur ffmpeg 9.0.1 : quatre morceaux d'une demi-seconde rendent
    // 52 trames pour 50 attendues, une de trop par branche. La grammaire
    // horaire est hostile, et c'est le défaut qui parle par elle.
    let timeline = timeline()?;
    assert_eq!(
        timeline.on_grid(Timecode::new(1, 2)?),
        Err(off((1, 2), (12, 25))?)
    );
    Ok(())
}

#[test]
fn a_negative_instant_on_the_frame_is_accepted_and_one_between_two_is_not() -> TestResult {
    let timeline = timeline()?;
    timeline.on_grid(Timecode::new(-3, 25)?)?;
    assert_eq!(
        timeline.on_grid(Timecode::new(-1, 50)?),
        Err(off((-1, 50), (-1, 25))?),
        "la trame contenante d'un instant négatif est celle d'avant"
    );
    Ok(())
}

#[test]
fn add_clip_refuses_a_position_off_the_frame() -> TestResult {
    let mut timeline = timeline()?;
    let (track, _) = placed(&mut timeline, 10, 1)?;
    let mut clip = seconds_at(&mut timeline, 0, 1)?;
    clip.position = Timecode::new(1, 3)?;
    assert_eq!(timeline.add_clip(track, clip), Err(off((1, 3), (8, 25))?));
    timeline.check_invariants()
}

#[test]
fn add_clip_refuses_an_end_off_the_frame_when_the_position_is_on_it() -> TestResult {
    // Une seconde de source à 9/10 occupe 10/9 s de piste : la position
    // est sur la trame, la fin ne l'est pas. Ne juger que la position
    // laisserait la borne suivante hors grille — le défaut même.
    let mut timeline = timeline()?;
    let (track, _) = placed(&mut timeline, 10, 1)?;
    let mut clip = seconds_at(&mut timeline, 0, 1)?;
    clip.speed = Ratio::new(9, 10)?;
    assert_eq!(timeline.add_clip(track, clip), Err(off((10, 9), (27, 25))?));
    timeline.check_invariants()
}

#[test]
fn a_refused_clip_leaves_the_index_untouched() -> TestResult {
    let mut timeline = timeline()?;
    let (track, _) = placed(&mut timeline, 10, 1)?;
    let mut clip = seconds_at(&mut timeline, 0, 1)?;
    clip.position = Timecode::new(1, 3)?;
    let id: ClipId = clip.id;
    assert!(timeline.add_clip(track, clip).is_err());
    assert_eq!(timeline.remove_clip(id), None, "pas indexé");
    assert_eq!(
        timeline.track(track).map(|track| track.clips().len()),
        Some(1),
        "rien n'est écrit sur la piste"
    );
    timeline.check_invariants()
}

#[test]
fn a_negative_start_on_the_frame_is_still_accepted() -> TestResult {
    // SV-081 s'appuie sur un calque qui commence avant zéro : son chemin
    // « pas de fenêtre » est `None` et non `Some([0, durée))` pour cette
    // seule raison. Ce ticket ne ferme pas ce trou.
    let mut timeline = timeline()?;
    let (track, _) = placed(&mut timeline, 10, 1)?;
    let mut early = seconds_at(&mut timeline, 0, 1)?;
    early.position = Timecode::new(-3, 25)?;
    timeline.add_clip(track, early)?;
    let text = timeline.add_track(TrackKind::Text, "T1")?;
    let layer = text_layer(&mut timeline, (-3, 25), (1, 1))?;
    timeline.add_layer(text, layer)?;
    timeline.check_invariants()
}

#[test]
fn validate_names_every_boundary_off_the_frame_and_repairs_none() -> TestResult {
    // L'état qu'un fichier écrit avant ce ticket porte : il s'écrit par la
    // pose interne, que la règle ne garde pas, comme la relecture sans
    // règles le fait (`serialize.rs`).
    let mut timeline = timeline()?;
    let track = timeline.add_track(TrackKind::Video, "V1")?;
    let mut clip: Clip = seconds_at(&mut timeline, 0, 1)?;
    clip.source = TimeRange::new(Timecode::ZERO, Timecode::new(17, 1_000)?)?;
    clip.position = Timecode::new(17, 1_000)?;
    timeline.place(track, clip)?;
    let named: Vec<ViolationKind> = timeline
        .validate()
        .into_iter()
        .map(|violation| violation.kind)
        .collect();
    assert_eq!(
        named,
        [
            ViolationKind::OffFrame {
                at: Timecode::new(17, 1_000)?,
                frame: Timecode::ZERO,
                rate: FrameRate::FPS_25,
                layer: None,
            },
            ViolationKind::OffFrame {
                at: Timecode::new(17, 500)?,
                frame: Timecode::ZERO,
                rate: FrameRate::FPS_25,
                layer: None,
            },
        ],
        "la position et la fin, chacune nommée"
    );
    // Le constat porte la cadence, comme le refus : c'est le chemin du
    // projet ancien, et rien d'autre ne publie la grille.
    assert_eq!(
        timeline.validate()[0].to_string(),
        "piste TrackId(0) : 17/1000 s hors trame : trame précédente 0/1 s à 25/1 i/s"
    );
    assert_eq!(timeline.repair()?, [], "rogner ne cale rien");
    assert_eq!(timeline.validate().len(), 2, "et le constat reste");
    Ok(())
}
