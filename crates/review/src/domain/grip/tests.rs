//! Le geste éprouvé sur la scène du projet de test (`edit/tests.rs`), à
//! l'échelle d'une vue neuve, 40 pixels par seconde, la tête de lecture
//! en zéro, sauf où l'épreuve en nomme d'autres. Un pixel y vaut 1/40 s,
//! une trame 1/24 s : chaque instant tiré est écrit à la main depuis ses
//! pixels, chaque attendu en trames.
//!
//! - `moving.rs` : le déplacement, et ce qui n'émet rien ;
//! - `trimming.rs` : le rognage des deux bords ;
//! - `fading.rs` : le fondu sur une coupe ;
//! - `layering.rs` : le déplacement et le rognage d'un calque ;
//! - `carrying.rs` : le port d'un média de la liste sur une piste ;
//! - `rolling.rs`, `gliding.rs` : le roll, le slip et le slide (SV-482).

mod carrying;
mod fading;
mod flocking;
mod gliding;
mod layering;
mod moving;
mod rolling;
mod trimming;

use svarog_timeline::Timecode;

use super::*;
use crate::domain::edit::tests::{
    TestResult, add_v2, at, clip, link, lock, placed, plan3, scene, seen_plan3, times, track,
    voice, voice_seen,
};
use crate::domain::{Op, Placed};

/// Ce que la vue neuve montre, la tête de lecture en `playhead`.
fn stage(playhead: Timecode) -> Stage {
    Stage {
        view: Viewport::default(),
        playhead,
        beats: std::sync::Arc::default(),
    }
}

/// Le geste après un appui sur `hold` et un glissé de `dx` pixels au-dessus
/// de la piste `over`, la tête de lecture en zéro.
fn dragged(scene: &Scene, hold: Hold, dx: i32, over: &str) -> Grip {
    let mut grip = Grip::default();
    grip.press(scene, stage(Timecode::ZERO), hold);
    grip.drag(scene, dx, Some(&track(over)));
    grip
}

/// Les clips que l'aperçu montre, `None` s'il ne montre pas de clips.
fn shown(grip: &Grip) -> Option<Vec<Placed>> {
    match grip.preview()? {
        Preview::Clips { placed, .. } => Some(placed.clone()),
        Preview::Fade { .. } | Preview::Medium { .. } => None,
    }
}

/// Les clips que l'aperçu ne montre plus, `None` s'il ne montre pas de
/// clips.
fn emptied(grip: &Grip) -> Option<Vec<ItemId>> {
    match grip.preview()? {
        Preview::Clips { emptied, .. } => Some(emptied.clone()),
        Preview::Fade { .. } | Preview::Medium { .. } => None,
    }
}

/// L'opération que le relâchement rend.
fn released(mut grip: Grip) -> Option<Op> {
    grip.release().map(|edit| edit.op)
}
