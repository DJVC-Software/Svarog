//! Une sélection déplacée d'un glissé (SV-404) : plan3 pris, la voix
//! choisie avec lui.

use super::*;

/// La sélection prise par plan3, la voix avec lui.
fn flock() -> Hold {
    Hold::Flock(clip("8"), vec![clip("9")])
}

/// Plan3 tiré de 12 pixels va en 151/24 s, comme seul ; la voix, partie
/// de 1 s, le suit du même écart de 7/24 s, sur sa piste. L'aperçu montre
/// les deux ; le relâchement rend un seul lot, plan3 (le plus avancé
/// dans le sens du geste) d'abord, gardé avec la voix.
#[test]
fn twelve_pixels_move_both_chosen_clips_in_one_batch() -> TestResult {
    let scene = scene(|_| {})?;
    let mut grip = dragged(&scene, flock(), 12, "4");
    let plan3_landed = placed("4", "8", at(151, 24)?, at(223, 24)?)?;
    let voice_landed = placed("5", "9", at(31, 24)?, at(271, 24)?)?;
    assert_eq!(shown(&grip), Some(vec![plan3_landed, voice_landed]));
    let edit = Edit {
        op: Op::Batch(vec![
            Op::Move {
                clip: clip("8"),
                track: track("4"),
                at: at(151, 24)?,
            },
            Op::Move {
                clip: clip("9"),
                track: track("5"),
                at: at(31, 24)?,
            },
        ]),
        guard: vec![plan3()?, voice()?],
    };
    assert_eq!(grip.release(), Some(edit));
    Ok(())
}

/// Plan3 tiré sur Voix, une rangée sous V1 : la voix irait une rangée
/// sous Voix, où aucune piste n'est. Ni aperçu ni opération.
#[test]
fn a_missing_lane_for_one_clip_sends_nothing() -> TestResult {
    let scene = scene(|_| {})?;
    let grip = dragged(&scene, flock(), 12, "5");
    assert_eq!(grip.preview(), None);
    assert_eq!(released(grip), None);
    Ok(())
}

/// LE CRITÈRE de SV-442 : V2 ajoutée se montre au-dessus de V1 ; plan3
/// tiré sur V2 monte d'une rangée, et la voix monte d'autant, sur V1 —
/// la rangée montrée au-dessus de Voix —, où le serveur jugera sa nature.
///
/// La mutation qu'elle tue, dans `flock.rs` : les rangs comptés dans
/// l'ordre du serveur, où V2 est deux rangs sous V1 et la voix n'a plus
/// de piste.
#[test]
fn the_selection_follows_the_rows_the_window_shows() -> TestResult {
    let scene = scene(add_v2)?;
    let grip = dragged(&scene, flock(), 12, "10");
    let Some(Op::Batch(moves)) = released(grip) else {
        return Err("aucun lot".into());
    };
    let tracks: Vec<_> = moves
        .iter()
        .filter_map(|op| match op {
            Op::Move { track, .. } => Some(track.0.as_str()),
            _ => None,
        })
        .collect();
    assert_eq!(tracks, ["10", "4"]);
    Ok(())
}

/// La voix liée à plan3 : elle le suit comme membre, et n'est pas
/// déplacée une seconde fois. Le relâchement rend un `move` seul.
#[test]
fn a_chosen_member_of_the_taken_clip_moves_once() -> TestResult {
    let scene = scene(|reply| link(reply, &[2, 3]))?;
    let grip = dragged(&scene, flock(), 12, "4");
    let moved = Op::Move {
        clip: clip("8"),
        track: track("4"),
        at: at(151, 24)?,
    };
    assert_eq!(released(grip), Some(moved));
    Ok(())
}

/// Voix verrouillée : l'appui sur plan3 ne prend rien.
#[test]
fn a_chosen_clip_on_a_locked_lane_stops_the_press() -> TestResult {
    let scene = scene(|reply| lock(reply, 1))?;
    let grip = dragged(&scene, flock(), 12, "4");
    assert_eq!(released(grip), None);
    Ok(())
}
