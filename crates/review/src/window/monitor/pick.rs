//! La pipette sur le moniteur (SV-447) : armée par la carte Incrustation
//! (`window/dropper.rs`), elle prend d'un clic la couleur du pixel que
//! l'image montre, et la pose en fond à rendre transparent, les réglages
//! de l'incrustation gardés.
//!
//! **La couleur vient de l'image composée** que le serveur a rendue :
//! c'est celle que l'œil voit. Prise avant qu'une incrustation ne la
//! retire, elle est celle du fond lui-même.

use egui::{CursorIcon, Id, Key as Pressed, Pos2, Rect, Sense, Ui};
use svarog_timeline::{Key, Rgb, TrackKind};

use super::super::dropper;
use super::fit;
use crate::domain::{Edit, ItemId, Scene, Shot};

/// Sous la pipette armée pour `clip`, l'image `shot` posée dans `room` ;
/// l'incrustation qu'un clic y demande.
pub(super) fn show(
    ui: &Ui,
    scene: &Scene,
    (room, shot): (Rect, &Shot),
    clip: &ItemId,
) -> Option<Edit> {
    if ui.input(|input| input.key_pressed(Pressed::Escape)) {
        dropper::disarm(ui.ctx());
        return None;
    }
    let place = fit(room, shot);
    let response = ui.interact(place, Id::new("pipette-moniteur"), Sense::click());
    if response.hovered() {
        ui.ctx().set_cursor_icon(CursorIcon::Crosshair);
    }
    if !response.clicked() {
        return None;
    }
    dropper::disarm(ui.ctx());
    let at = response.interact_pointer_pos()?;
    let color = color_at(shot, place, at)?;
    let held = held_key(scene, clip);
    let key = held.map_or_else(|| Key::of(color), |key| Key { color, ..key });
    Edit::key(scene, clip, Some(key))
}

/// La couleur du pixel de `shot` sous `at`, l'image posée à `place`.
fn color_at(shot: &Shot, place: Rect, at: Pos2) -> Option<Rgb> {
    let share = (at - place.min) / place.size();
    let pixel = |share: f32, side: u32| {
        #[expect(
            clippy::cast_possible_truncation,
            clippy::cast_sign_loss,
            clippy::cast_precision_loss,
            reason = "un rang de pixel, borné à l'image"
        )]
        let rank = (share * side as f32)
            .floor()
            .clamp(0.0, side.saturating_sub(1) as f32) as usize;
        rank
    };
    let (column, row) = (pixel(share.x, shot.width), pixel(share.y, shot.height));
    let start = (row * usize::try_from(shot.width).ok()? + column) * 4;
    let [red, green, blue] = shot.rgba.get(start..start + 3)? else {
        return None;
    };
    Some(Rgb {
        r: *red,
        g: *green,
        b: *blue,
    })
}

/// L'incrustation que le clip `clip` porte déjà.
fn held_key(scene: &Scene, clip: &ItemId) -> Option<Key> {
    let lanes = scene
        .lanes()
        .iter()
        .filter(|lane| lane.kind == TrackKind::Video);
    let block = lanes
        .flat_map(|lane| lane.clips.items())
        .find(|block| block.id == *clip)?;
    block.video_effects.as_ref()?.key
}
