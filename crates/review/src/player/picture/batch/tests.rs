//! Le découpage du chemin en lots, sur un montage de trois morceaux d'une
//! seconde à 25 i/s, sans rien décoder.

use std::error::Error;

use svarog_timeline::{FrameRate, Timecode};

use super::{Cursor, Plan, Turn};
use crate::domain::{Piece, Reel, Route};
use crate::player::gate::State;

type TestResult = Result<(), Box<dyn Error>>;

/// L'état d'une lecture de trois morceaux d'une seconde, prêts selon
/// `ready`.
fn state(ready: [bool; 3]) -> Result<State, Box<dyn Error>> {
    let mut pieces = Vec::new();
    for (index, ready) in (0..).zip(ready) {
        pieces.push(Piece {
            file: format!("{index}.mp4"),
            start: Timecode::new(index, 1)?,
            end: Timecode::new(index + 1, 1)?,
            ready,
        });
    }
    let reel = Reel {
        pieces,
        sources: Vec::new(),
        stem: None,
        texts: None,
        captions: Vec::new(),
        duration: Timecode::new(3, 1)?,
        width: 2,
        height: 2,
    };
    Ok(State {
        reel,
        horizon: 0,
        closed: false,
    })
}

/// Le découpage d'un chemin de `route` à `speed`, en lots de l'arrière de
/// `window` trames.
fn plan(route: Route, speed: i64, window: i64) -> Plan {
    Plan {
        route,
        speed,
        rate: FrameRate::FPS_25,
        window,
        backward: route.unit(1) < route.unit(0),
    }
}

/// Les unités de chaque lot jusqu'à `batches`, et les rangs de leurs
/// trames.
fn walked(plan: &Plan, state: &State, batches: usize) -> Vec<Vec<(i64, i64)>> {
    let mut cursor = Cursor::default();
    let mut walked = Vec::new();
    while walked.len() < batches {
        let Some(Turn::Ready(batch)) = plan.at(state, cursor) else {
            break;
        };
        let shown = (batch.from..batch.to)
            .map(|shown| (plan.step_of(&batch, shown), plan.unit_of(&batch, shown)))
            .collect();
        walked.push(shown);
        cursor = plan.next(&batch);
    }
    walked
}

/// Tue : un lot qui passe la fin de son morceau, ou un morceau suivant
/// sauté.
#[test]
fn forward_a_batch_is_the_rest_of_its_piece() -> TestResult {
    let state = state([true; 3])?;
    let walked = walked(&plan(Route::new(20, false, None, 75), 1, 8), &state, 2);
    assert_eq!(walked[0], (0..5).map(|k| (k, 20 + k)).collect::<Vec<_>>());
    assert_eq!(walked[1].first(), Some(&(5, 25)));
    assert_eq!(walked[1].len(), 25);
    Ok(())
}

/// LE CRITÈRE de l'image en arrière : elle se lit en remontant, par lots
/// bornés, et le morceau d'avant suit le premier trame pour trame.
#[test]
fn backward_batches_climb_down_within_the_window() -> TestResult {
    let state = state([true; 3])?;
    let walked = walked(&plan(Route::new(30, true, None, 75), 1, 4), &state, 3);
    assert_eq!(walked[0], [(0, 29), (1, 28), (2, 27), (3, 26)]);
    assert_eq!(walked[1], [(4, 25)]);
    assert_eq!(walked[2][0], (5, 24));
    Ok(())
}

/// Tue : une trame accélérée hors des multiples de la vitesse, qui
/// décalerait l'image de l'horloge.
#[test]
fn faster_only_steps_on_the_speed_are_shown() -> TestResult {
    let state = state([true; 3])?;
    let walked = walked(&plan(Route::new(22, false, None, 75), 4, 8), &state, 2);
    assert_eq!(walked[0], [(0, 22)]);
    assert_eq!(walked[1][..2], [(4, 26), (8, 30)]);
    Ok(())
}

/// Tue : la boucle qui ne repart pas de son entrée, ou un morceau pas
/// prêt lu quand même.
#[test]
fn a_loop_comes_back_to_its_entry_and_waits_for_a_piece() -> TestResult {
    let ready = state([true; 3])?;
    let looped = plan(Route::new(45, false, Some((10, 50)), 75), 1, 8);
    let walked = walked(&looped, &ready, 2);
    assert_eq!(walked[0].last(), Some(&(4, 49)));
    assert_eq!(walked[1].first(), Some(&(5, 10)));
    let waiting = state([false, true, true])?;
    assert!(looped.at(&waiting, Cursor { step: 5, shown: 0 }).is_none());
    Ok(())
}
