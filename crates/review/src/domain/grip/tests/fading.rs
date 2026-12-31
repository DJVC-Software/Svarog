//! Le fondu posé d'un glissé, `Alt` tenu, sur une coupe.

use super::*;

use svarog_timeline::TimeRange;

use crate::domain::{Extent, ZoomStep};

/// La coupe entre plan2 et plan3, en 6 s, tirée de 12 pixels : 3/10 s de
/// part et d'autre, 7,2 trames, posées sur 7. Le fondu dure 14 trames,
/// 7/12 s, son emprise va de 137/24 s à 151/24 s, et la garde porte les
/// deux clips de la coupe. Tirée de −12 pixels, le même fondu.
///
/// Les mutations qu'il tue : la durée prise au double de l'écart brut,
/// 3/5 s ; à la moitié seule, 7/24 s ; l'écart vers le début, négatif, qui
/// ne ferait aucun fondu.
#[test]
fn an_alt_drag_of_twelve_pixels_on_a_cut_lays_seven_twelfths() -> TestResult {
    let scene = scene(|_| {})?;
    let mut grip = dragged(&scene, Hold::Cut(track("4"), at(6, 1)?), 12, "4");
    let footprint = TimeRange::new(at(137, 24)?, at(7, 12)?)?;
    let shown = Preview::Fade {
        track: track("4"),
        at: at(6, 1)?,
        footprint,
    };
    assert_eq!(grip.preview(), Some(&shown));
    let fade = Op::Fade {
        track: track("4"),
        at: at(6, 1)?,
        duration: at(7, 12)?,
        kind: svarog_timeline::TransitionKind::CrossFade,
    };
    let plan2 = placed("4", "7", at(3, 1)?, at(6, 1)?)?;
    let edit = Edit {
        op: fade.clone(),
        guard: vec![plan2, plan3()?],
    };
    assert_eq!(grip.release(), Some(edit));
    let back = dragged(&scene, Hold::Cut(track("4"), at(6, 1)?), -12, "4");
    assert_eq!(released(back), Some(fade));
    Ok(())
}

/// Au plus près, 640 pixels par seconde, 6 pixels font 3/320 s, moins
/// d'un quart de trame : le fondu dure quand même deux trames, 1/12 s.
///
/// La mutation qu'il tue : la moitié posée sur zéro trame, un fondu nul
/// que le rendu refuserait, ou rien.
#[test]
fn a_short_alt_drag_lays_two_frames() -> TestResult {
    let scene = scene(|_| {})?;
    let extent = Extent {
        start: Timecode::ZERO,
        end: at(11, 1)?,
    };
    let mut view = Viewport::default();
    for _ in 0..4 {
        view = view.zoomed(ZoomStep::In, 0, extent);
    }
    let mut grip = Grip::default();
    let playhead = Timecode::ZERO;
    grip.press(
        &scene,
        Stage {
            view,
            playhead,
            beats: std::sync::Arc::default(),
        },
        Hold::Cut(track("4"), at(6, 1)?),
    );
    grip.drag(&scene, 6, Some(&track("4")));
    let fade = Op::Fade {
        track: track("4"),
        at: at(6, 1)?,
        duration: at(1, 12)?,
        kind: svarog_timeline::TransitionKind::CrossFade,
    };
    assert_eq!(released(grip), Some(fade));
    Ok(())
}

/// Un appui `Alt` où aucun clip ne finit et n'en commence un autre : dans
/// plan3, au début de plan1, à la fin de plan3. Un appui sur la coupe de
/// V1 verrouillée. Un appui sur la coupe relâché sans glissé. Rien.
///
/// Les mutations qu'il tue, dans `edit/party.rs` : une coupe admise d'un
/// seul de ses deux clips ; le verrou non lu ; dans `grip/reach.rs`, un
/// écart nul qui poserait le fondu de deux trames.
#[test]
fn an_alt_press_off_a_cut_on_a_locked_track_or_without_a_drag_lays_nothing() -> TestResult {
    let scene_open = scene(|_| {})?;
    for off in [at(15, 2)?, Timecode::ZERO, at(9, 1)?] {
        let grip = dragged(&scene_open, Hold::Cut(track("4"), off), 12, "4");
        assert_eq!(grip.preview(), None, "{off:?}");
        assert_eq!(released(grip), None, "{off:?}");
    }
    let locked = scene(|reply| lock(reply, 0))?;
    let grip = dragged(&locked, Hold::Cut(track("4"), at(6, 1)?), 12, "4");
    assert_eq!(released(grip), None);
    let still = dragged(&scene_open, Hold::Cut(track("4"), at(6, 1)?), 0, "4");
    assert_eq!(still.preview(), None);
    assert_eq!(released(still), None);
    Ok(())
}
