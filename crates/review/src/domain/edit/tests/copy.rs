//! Copier, coller, dupliquer, lier (SV-399), une sélection (SV-404), sur le projet de test
//! (`tests.rs`) : ce qui ne part pas, la fenêtre l'ayant éprouvé partir
//! (`window/tests/selection.rs`).

use serde_json::Value;

use svarog_timeline::Timecode;

use super::{TestResult, at, clip, lock, scene};
use crate::domain::grip::Stage;
use crate::domain::{Copied, Edit, Op, Viewport};

/// La vue d'ouverture, la tête de lecture en zéro.
fn stage() -> Stage {
    Stage {
        view: Viewport::default(),
        playhead: svarog_timeline::Timecode::ZERO,
        beats: std::sync::Arc::default(),
    }
}

#[test]
fn a_clip_at_another_speed_gives_no_copy_and_no_duplicate() -> TestResult {
    let scene = scene(|reply| reply["clips"][0]["speed"] = Value::from("1/2"))?;
    assert_eq!(Copied::of(&scene, &[clip("6")]), None);
    assert_eq!(Edit::duplicate(&scene, &[clip("6")]), None);
    assert!(Copied::of(&scene, &[clip("7")]).is_some());
    Ok(())
}

#[test]
fn a_copy_does_not_paste_on_its_track_once_locked() -> TestResult {
    let open = scene(|_| {})?;
    let copied = Copied::of(&open, &[clip("6")]).ok_or("plan1 non copié")?;
    let locked = scene(|reply| lock(reply, 0))?;
    assert!(Edit::paste(&open, &copied, &stage()).is_some());
    assert_eq!(Edit::paste(&locked, &copied, &stage()), None);
    Ok(())
}

#[test]
fn a_link_needs_two_open_clips_and_an_unlink_a_linked_one() -> TestResult {
    let open = scene(|_| {})?;
    assert_eq!(Edit::link(&open, &[clip("6")]), None);
    assert!(Edit::link(&open, &[clip("6"), clip("9")]).is_some());
    let locked = scene(|reply| lock(reply, 1))?;
    assert_eq!(Edit::link(&locked, &[clip("6"), clip("9")]), None);
    assert_eq!(Edit::unlink(&open, &clip("6")), None);
    Ok(())
}

/// Les instants et les pistes des opérations d'un lot de poses.
fn placements(edit: &Edit) -> Vec<(String, Timecode)> {
    let Op::Batch(ops) = &edit.op else {
        return Vec::new();
    };
    ops.iter()
        .filter_map(|op| match op {
            Op::Overwrite { track, at, .. } | Op::Insert { track, at, .. } => {
                Some((track.0.clone(), *at))
            }
            _ => None,
        })
        .collect()
}

/// plan2 (V1, en 3 s) et la voix (Voix, en 1 s) collés à la tête de lecture
/// en 20 s : un lot de deux écrasements, la voix en 20 s, plan2 deux
/// secondes après, chacun sur sa piste.
#[test]
fn two_clips_paste_as_one_batch_keeping_their_gap_and_tracks() -> TestResult {
    let scene = scene(|_| {})?;
    let copied = Copied::of(&scene, &[clip("7"), clip("9")]).ok_or("rien de copié")?;
    let stage = Stage {
        playhead: at(20, 1)?,
        ..stage()
    };
    let pasted = Edit::paste(&scene, &copied, &stage).ok_or("rien de collé")?;
    let expected = [("4".to_owned(), at(22, 1)?), ("5".to_owned(), at(20, 1)?)];
    assert_eq!(placements(&pasted), expected);
    assert!(pasted.guard.is_empty());
    Ok(())
}

/// plan1 et plan2 dupliqués : un lot de deux insertions, celle d'après
/// plan2 (en 6 s) d'abord, puis celle d'après plan1 (en 3 s), chacun gardé.
#[test]
fn two_clips_duplicate_as_one_batch_from_the_latest() -> TestResult {
    let scene = scene(|_| {})?;
    let duplicated = Edit::duplicate(&scene, &[clip("6"), clip("7")]).ok_or("rien de dupliqué")?;
    let expected = [("4".to_owned(), at(6, 1)?), ("4".to_owned(), at(3, 1)?)];
    assert_eq!(placements(&duplicated), expected);
    assert_eq!(duplicated.guard.len(), 2);
    Ok(())
}

/// plan1 à la moitié de sa vitesse, plan2 à la sienne : seul plan2 est
/// copié, et son collage est un écrasement seul, non un lot.
#[test]
fn a_clip_at_another_speed_is_left_out_of_a_copy() -> TestResult {
    let scene = scene(|reply| reply["clips"][0]["speed"] = Value::from("1/2"))?;
    let copied = Copied::of(&scene, &[clip("6"), clip("7")]).ok_or("rien de copié")?;
    let pasted = Edit::paste(&scene, &copied, &stage()).ok_or("rien de collé")?;
    assert!(matches!(pasted.op, Op::Overwrite { .. }), "{pasted:?}");
    Ok(())
}
