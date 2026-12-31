//! Le fondu enchaîné d'une coupe, posé ou retiré d'un geste (SV-400), sur
//! le projet de test (`tests.rs`) : la coupe de 3 s joint plan1 (clip 6) à
//! plan2 (clip 7) sur V1, et porte un fondu d'une demi-seconde.

use serde_json::{Value, json};

use super::{TestResult, at, clip, lock, scene, track};
use crate::domain::{Edit, Op};

/// La page sans fondu, plan1 raccourci à `frames` trames, à 24 i/s, qui
/// finit toujours en 3 s.
fn short_plan1(reply: &mut Value, frames: i64) {
    reply["transitions"] = json!([]);
    let plan1 = &mut reply["clips"][0];
    plan1["position"] = json!(format!("{}/24", 72 - frames));
    plan1["duration"] = json!(format!("{frames}/24"));
    plan1["source"]["duration"] = json!(format!("{frames}/24"));
    plan1["source"]["end"] = json!(format!("{}/24", 12 + frames));
}

#[test]
fn a_fade_on_a_cut_is_taken_off() -> TestResult {
    let edit = Edit::cross_fade(&scene(|_| {})?, &clip("7"), at(3, 1)?).ok_or("rien")?;
    let unfade = Op::Unfade {
        track: track("4"),
        at: at(3, 1)?,
    };
    assert_eq!(edit.op, unfade);
    Ok(())
}

#[test]
fn a_bare_cut_gets_half_a_second_of_cross_fade() -> TestResult {
    let bare = scene(|reply| reply["transitions"] = json!([]))?;
    let edit = Edit::cross_fade(&bare, &clip("6"), at(3, 1)?).ok_or("rien")?;
    let fade = Op::Fade {
        track: track("4"),
        at: at(3, 1)?,
        duration: at(1, 2)?,
        kind: svarog_timeline::TransitionKind::CrossFade,
    };
    assert_eq!(edit.op, fade);
    Ok(())
}

#[test]
fn the_fade_shrinks_to_the_shorter_clip_in_whole_frame_pairs() -> TestResult {
    let short = scene(|reply| short_plan1(reply, 5))?;
    let edit = Edit::cross_fade(&short, &clip("7"), at(3, 1)?).ok_or("rien")?;
    let fade = Op::Fade {
        track: track("4"),
        at: at(3, 1)?,
        duration: at(4, 24)?,
        kind: svarog_timeline::TransitionKind::CrossFade,
    };
    assert_eq!(edit.op, fade);
    Ok(())
}

#[test]
fn no_fade_off_a_cut_on_a_locked_track_or_next_to_a_one_frame_clip() -> TestResult {
    let open = scene(|_| {})?;
    assert_eq!(Edit::cross_fade(&open, &clip("7"), at(9, 2)?), None);
    assert_eq!(Edit::cross_fade(&open, &clip("9"), at(3, 1)?), None);
    let locked = scene(|reply| lock(reply, 0))?;
    assert_eq!(Edit::cross_fade(&locked, &clip("7"), at(3, 1)?), None);
    let tiny = scene(|reply| short_plan1(reply, 1))?;
    assert_eq!(Edit::cross_fade(&tiny, &clip("7"), at(3, 1)?), None);
    Ok(())
}
