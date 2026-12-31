//! Le déplacement d'un clip, le long de sa piste et vers une autre, et
//! les gestes qui n'émettent rien.

use super::*;

/// Plan3 commence à 6 s ; tiré de 12 pixels, il est à 63/10 s, 151,2
/// trames : le relâchement le propose en 151/24 s, sur sa propre piste,
/// et garde plan3 tel que la scène le place. L'aperçu le montre là.
///
/// Les mutations qu'il tue : la position brute proposée au lieu de la
/// position aimantée ; la piste visée prise à la piste d'arrivée par
/// défaut d'une autre ; une garde vide.
#[test]
fn twelve_pixels_move_the_clip_to_frame_151_on_its_own_track() -> TestResult {
    let scene = scene(|_| {})?;
    let mut grip = dragged(&scene, Hold::Body(clip("8")), 12, "4");
    let landed = placed("4", "8", at(151, 24)?, at(223, 24)?)?;
    assert_eq!(shown(&grip), Some(vec![landed]));
    let edit = Edit {
        op: Op::Move {
            clip: clip("8"),
            track: track("4"),
            at: at(151, 24)?,
        },
        guard: vec![plan3()?],
    };
    assert_eq!(grip.release(), Some(edit));
    assert_eq!(grip.release(), None);
    Ok(())
}

/// V1 verrouillée : un appui sur plan3, deux cents images de glissé, et
/// ni aperçu ni opération.
///
/// La mutation qu'elle tue, dans `edit/party.rs` : le verrou de la piste
/// du clip non lu, qui laisse partir un `move` que le serveur refuse en
/// `track_locked`.
#[test]
fn a_press_on_a_locked_track_sends_nothing_after_two_hundred_drags() -> TestResult {
    let scene = scene(|reply| lock(reply, 0))?;
    let mut grip = Grip::default();
    grip.press(&scene, stage(Timecode::ZERO), Hold::Body(clip("8")));
    for dx in 1..=200 {
        grip.drag(&scene, dx, Some(&track("4")));
        assert_eq!(grip.preview(), None, "{dx} px");
    }
    assert_eq!(grip.release(), None);
    Ok(())
}

/// Échap après 12 pixels : l'aperçu tombe, et le relâchement ne rend rien.
///
/// La mutation qu'il tue : Échap qui ne fait rien.
#[test]
fn escape_then_release_sends_nothing() -> TestResult {
    let scene = scene(|_| {})?;
    let mut grip = dragged(&scene, Hold::Body(clip("8")), 12, "4");
    assert!(grip.preview().is_some());
    grip.cancel();
    assert_eq!(grip.preview(), None);
    assert_eq!(grip.release(), None);
    Ok(())
}

/// Un glissé revenu à zéro pixel, ou un appui relâché sans glissé : rien.
///
/// La mutation qu'il tue : l'écart nul proposé, un `move` de plan3 en
/// 6 s qui n'écrirait rien.
#[test]
fn a_drag_back_to_zero_sends_nothing() -> TestResult {
    let scene = scene(|_| {})?;
    let mut back = dragged(&scene, Hold::Body(clip("8")), 12, "4");
    back.drag(&scene, 0, Some(&track("4")));
    assert_eq!(back.preview(), None);
    assert_eq!(back.release(), None);
    let mut still = Grip::default();
    still.press(&scene, stage(Timecode::ZERO), Hold::Body(clip("8")));
    assert_eq!(still.release(), None);
    Ok(())
}

/// Une troisième piste, V2, et Voix verrouillée. Plan3 tiré au-dessus de
/// V2 y va ; puis au-dessus de Voix, ou d'aucune piste, il reste sur V2,
/// la dernière visée, et non sur V1, la sienne.
///
/// Les mutations qu'il tue : la piste sous le pointeur ignorée ; une
/// piste verrouillée visée ; la piste de l'appui reprise au-dessus d'une
/// piste verrouillée ou d'aucune.
#[test]
fn the_lane_under_the_pointer_is_the_target_and_a_locked_one_keeps_the_last() -> TestResult {
    let scene = scene(|reply| {
        add_v2(reply);
        lock(reply, 1);
    })?;
    let mut grip = dragged(&scene, Hold::Body(clip("8")), 12, "10");
    let on_v2 = Some(vec![placed("10", "8", at(151, 24)?, at(223, 24)?)?]);
    assert_eq!(shown(&grip), on_v2);
    grip.drag(&scene, 12, Some(&track("5")));
    assert_eq!(shown(&grip), on_v2);
    grip.drag(&scene, 12, None);
    let moved = Op::Move {
        clip: clip("8"),
        track: track("10"),
        at: at(151, 24)?,
    };
    assert_eq!(released(grip), Some(moved));
    Ok(())
}

/// Plan3 lié à la voix. Tiré de 12 pixels, 7/24 s : la voix est montrée
/// du même écart sur sa propre piste, en [31/24, 271/24), même quand plan3
/// va sur V2 ; la garde porte les deux.
///
/// Les mutations qu'il tue : un membre laissé en place ; un membre emmené
/// sur la piste visée ; la garde réduite au clip tiré.
#[test]
fn a_linked_member_moves_by_the_same_delta_on_its_own_track() -> TestResult {
    let scene = scene(|reply| {
        add_v2(reply);
        link(reply, &[2, 3]);
    })?;
    let mut grip = dragged(&scene, Hold::Body(clip("8")), 12, "4");
    let voice_moved = placed("5", "9", at(31, 24)?, at(271, 24)?)?;
    let both = vec![
        placed("4", "8", at(151, 24)?, at(223, 24)?)?,
        voice_moved.clone(),
    ];
    assert_eq!(shown(&grip), Some(both));
    grip.drag(&scene, 12, Some(&track("10")));
    let on_v2 = vec![placed("10", "8", at(151, 24)?, at(223, 24)?)?, voice_moved];
    assert_eq!(shown(&grip), Some(on_v2));
    let guard = grip.release().map(|edit| edit.guard);
    assert_eq!(guard, Some(vec![plan3()?, voice()?]));
    Ok(())
}

/// Plan3 lié à la voix, Voix verrouillée : le geste ne part pas, que le
/// serveur refuserait sur le membre.
///
/// La mutation qu'il tue, dans `edit/party.rs` : le verrou d'un membre
/// non lu.
#[test]
fn a_member_on_a_locked_track_stops_the_gesture() -> TestResult {
    let scene = scene(|reply| {
        link(reply, &[2, 3]);
        lock(reply, 1);
    })?;
    let mut grip = dragged(&scene, Hold::Body(clip("8")), 12, "4");
    assert_eq!(grip.preview(), None);
    assert_eq!(grip.release(), None);
    Ok(())
}

/// Plan3 tiré de 204 pixels au-dessus de Voix : 6 + 51/10 s, à 4 pixels
/// de la fin de la voix, 11 s, qui le tient. Les bords de V1, sa piste,
/// n'en tiendraient aucun, et 111/10 s irait à la trame 266, 133/12 s.
///
/// La mutation qu'il tue : les bords pris sur la piste de l'appui au lieu
/// de la piste visée.
#[test]
fn the_edges_of_the_lane_under_the_pointer_hold_the_clip() -> TestResult {
    let scene = scene(|_| {})?;
    let grip = dragged(&scene, Hold::Body(clip("8")), 204, "5");
    let moved = Op::Move {
        clip: clip("8"),
        track: track("5"),
        at: at(11, 1)?,
    };
    assert_eq!(released(grip), Some(moved));
    Ok(())
}

/// La tête de lecture en 12 s. La voix, 10 s de long, tirée de 44
/// pixels : 21/10 s, sa fin à 121/10 s, à 4 pixels de la tête de lecture,
/// qui la tient : la voix commence en 2 s. Sans cela, 21/10 s irait à la
/// trame 50, 25/12 s.
///
/// Les mutations qu'il tue : la fin d'un clip déplacé non aimantée ; la
/// tête de lecture absente des cibles.
#[test]
fn the_end_of_a_moved_clip_snaps_to_the_playhead() -> TestResult {
    let scene = scene(|_| {})?;
    let mut grip = Grip::default();
    grip.press(&scene, stage(at(12, 1)?), Hold::Body(clip("9")));
    grip.drag(&scene, 44, Some(&track("5")));
    let moved = Op::Move {
        clip: clip("9"),
        track: track("5"),
        at: at(2, 1)?,
    };
    assert_eq!(released(grip), Some(moved));
    Ok(())
}

/// Ni le clip tiré ni ses membres n'aimantent : ils bougent avec lui. La
/// voix, seule sur sa piste, tirée de 4 pixels, va en 11/10 s, trame 26,
/// 13/12 s, et non sur son propre début. Plan3 lié à la voix, tiré de
/// −196 pixels au-dessus de Voix, va en 11/10 s, trame 26, et non sur le
/// début de la voix, à 4 pixels, qui bouge avec lui.
///
/// Les mutations qu'il tue : les bords du clip tiré parmi les cibles ;
/// ceux de ses membres.
#[test]
fn neither_the_clip_nor_its_members_hold_the_move() -> TestResult {
    let alone = scene(|_| {})?;
    let voice_moved = Op::Move {
        clip: clip("9"),
        track: track("5"),
        at: at(13, 12)?,
    };
    let grip = dragged(&alone, Hold::Body(clip("9")), 4, "5");
    assert_eq!(released(grip), Some(voice_moved));
    let linked = scene(|reply| link(reply, &[2, 3]))?;
    let plan3_moved = Op::Move {
        clip: clip("8"),
        track: track("5"),
        at: at(13, 12)?,
    };
    let grip = dragged(&linked, Hold::Body(clip("8")), -196, "5");
    assert_eq!(released(grip), Some(plan3_moved));
    Ok(())
}

/// Un temps fort de musique à 32/5 s (SV-432) : plan3 tiré de 12 pixels,
/// à 63/10 s, en est à 1/10 s, moins que les six pixels de l'aimant ; il
/// s'y pose, sur la trame la plus proche, 154/24 s, au lieu de 151/24 s.
///
/// La mutation qu'il tue : les temps forts de l'appui oubliés par l'aimant.
#[test]
fn a_clip_dragged_near_a_beat_lands_on_it() -> TestResult {
    let scene = scene(|_| {})?;
    let mut grip = Grip::default();
    let stage = Stage {
        beats: vec![at(32, 5)?].into(),
        ..stage(Timecode::ZERO)
    };
    grip.press(&scene, stage, Hold::Body(clip("8")));
    grip.drag(&scene, 12, Some(&track("4")));
    let edit = grip.release().ok_or("rien de proposé")?;
    let Op::Move { at: landed, .. } = edit.op else {
        return Err(format!("pas un déplacement : {:?}", edit.op).into());
    };
    assert_eq!(landed, at(154, 24)?);
    Ok(())
}
