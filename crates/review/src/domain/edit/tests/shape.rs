//! La forme et la durée d'une transition, choisies d'un geste (SV-444),
//! sur le projet de test (`tests.rs`) : la coupe de 3 s de V1 (piste 4)
//! porte un fondu enchaîné d'une demi-seconde.

use serde_json::json;
use svarog_timeline::TransitionKind;

use super::{TestResult, at, lock, scene, track};
use crate::domain::{Edit, Op};

#[test]
fn a_new_shape_replaces_the_kind_and_keeps_the_duration() -> TestResult {
    let scene = scene(|_| {})?;
    let edit = Edit::shape(&scene, &track("4"), at(3, 1)?, TransitionKind::WipeFromLeft);
    let wipe = Op::Fade {
        track: track("4"),
        at: at(3, 1)?,
        duration: at(1, 2)?,
        kind: TransitionKind::WipeFromLeft,
    };
    assert_eq!(edit.map(|edit| edit.op), Some(wipe));
    Ok(())
}

#[test]
fn a_shape_on_a_bare_cut_takes_the_default_duration() -> TestResult {
    let bare = scene(|reply| reply["transitions"] = json!([]))?;
    let edit = Edit::shape(&bare, &track("4"), at(3, 1)?, TransitionKind::ZoomIn);
    let zoom = Op::Fade {
        track: track("4"),
        at: at(3, 1)?,
        duration: at(1, 2)?,
        kind: TransitionKind::ZoomIn,
    };
    assert_eq!(edit.map(|edit| edit.op), Some(zoom));
    Ok(())
}

#[test]
fn the_shape_a_cut_already_carries_or_no_cut_writes_nothing() -> TestResult {
    let open = scene(|_| {})?;
    let same = Edit::shape(&open, &track("4"), at(3, 1)?, TransitionKind::CrossFade);
    assert_eq!(same, None);
    let off = Edit::shape(&open, &track("4"), at(9, 2)?, TransitionKind::Blur);
    assert_eq!(off, None);
    let locked = scene(|reply| lock(reply, 0))?;
    let shut = Edit::shape(&locked, &track("4"), at(3, 1)?, TransitionKind::Blur);
    assert_eq!(shut, None);
    Ok(())
}

#[test]
fn a_new_duration_keeps_the_shape() -> TestResult {
    let wiped = scene(|reply| reply["transitions"][0]["kind"] = json!("wipe_from_left"))?;
    let edit = Edit::stretch(&wiped, &track("4"), at(3, 1)?, at(1, 1)?);
    let longer = Op::Fade {
        track: track("4"),
        at: at(3, 1)?,
        duration: at(1, 1)?,
        kind: TransitionKind::WipeFromLeft,
    };
    assert_eq!(edit.map(|edit| edit.op), Some(longer));
    let unchanged = Edit::stretch(&wiped, &track("4"), at(3, 1)?, at(1, 2)?);
    assert_eq!(unchanged, None);
    Ok(())
}

#[test]
fn removing_takes_the_transition_off_and_a_bare_cut_gives_nothing() -> TestResult {
    let open = scene(|_| {})?;
    let edit = Edit::unshape(&open, &track("4"), at(3, 1)?);
    let off = Op::Unfade {
        track: track("4"),
        at: at(3, 1)?,
    };
    assert_eq!(edit.map(|edit| edit.op), Some(off));
    let bare = scene(|reply| reply["transitions"] = json!([]))?;
    assert_eq!(Edit::unshape(&bare, &track("4"), at(3, 1)?), None);
    Ok(())
}

#[test]
fn a_page_with_a_library_shape_reads_it() -> TestResult {
    let pushed = scene(|reply| reply["transitions"][1]["kind"] = json!("push_from_bottom"))?;
    let lane = pushed
        .lanes()
        .iter()
        .find(|lane| lane.track_id == track("4"));
    let fade = lane.and_then(|lane| lane.fade(at(6, 1).ok()?));
    assert_eq!(
        fade.map(|fade| fade.kind.clone()),
        Some(TransitionKind::PushFromBottom)
    );
    Ok(())
}
