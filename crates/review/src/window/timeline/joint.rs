//! Le lâcher d'une vignette du panneau « Transitions » sur une coupe
//! (SV-444) : sa forme s'y pose d'un seul `set_transition`, à la durée de
//! la transition qu'elle remplace, ou à la durée par défaut d'un fondu
//! (`domain/edit/shape.rs`).
//!
//! **La coupe visée est la plus proche du pointeur sur la piste vidéo
//! survolée**, à moins de [`REACH`] points : un trait la montre pendant le
//! survol. Ailleurs, rien ne se lâche, et egui oublie la vignette portée
//! au relâchement.

use egui::{DragAndDrop, Stroke, Ui};
use svarog_timeline::{Timecode, TrackKind};

use super::Canvas;
use crate::domain::{Edit, Lane, Scene};
use crate::look::ACCENT;
use crate::window::shapes::{self, Lifted};
use crate::window::{Ask, lanes};

/// La plus grande distance, en points, entre le pointeur et la coupe qu'il
/// vise.
const REACH: f32 = 24.0;

/// Ce qu'une vignette portée au-dessus de `canvas` demande : au
/// relâchement près d'une coupe, sa forme posée ; avant, le trait qui
/// montre la coupe visée.
pub(super) fn show(ui: &Ui, scene: &Scene, canvas: &Canvas) -> Option<Ask> {
    if !shapes::carried(ui) {
        return None;
    }
    let (released, at) = ui.input(|input| {
        let pointer = &input.pointer;
        (pointer.any_released(), pointer.interact_pos())
    });
    let at = at.filter(|at| canvas.area.x_range().contains(at.x))?;
    let track = lanes::under(canvas, scene, at.y)?;
    let lane = scene.lanes().iter().find(|lane| lane.track_id == *track)?;
    let cut = nearest(lane, canvas, at.x)?;
    if !released {
        let stroke = Stroke::new(2.0, ACCENT);
        ui.painter_at(canvas.area)
            .vline(canvas.x(cut), canvas.lanes.y_range(), stroke);
        return None;
    }
    let lifted = DragAndDrop::take_payload::<Lifted>(ui.ctx())?;
    Edit::shape(scene, track, cut, lifted.0.clone()).map(Ask::Write)
}

/// La coupe de la piste vidéo `lane` la plus proche de l'abscisse `x`, à
/// moins de [`REACH`] points.
fn nearest(lane: &Lane, canvas: &Canvas, x: f32) -> Option<Timecode> {
    if lane.kind != TrackKind::Video {
        return None;
    }
    let clips = lane.clips.items();
    let cuts = clips
        .iter()
        .zip(clips.iter().skip(1))
        .map(|(outgoing, _)| outgoing.span.end())
        .filter(|at| lane.fade_at(*at).is_some());
    let distance = |at: &Timecode| (canvas.x(*at) - x).abs();
    cuts.filter(|at| distance(at) <= REACH)
        .min_by(|a, b| distance(a).total_cmp(&distance(b)))
}
