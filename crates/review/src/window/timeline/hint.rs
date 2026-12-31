//! Une timeline sans rien dessus le dit (SV-388) : un projet neuf porte
//! ses quatre pistes vides et un moniteur noir, sans rien qui dise quoi
//! faire. Au milieu du temps, en retrait, comment y mettre un premier
//! média ; dès qu'un clip ou un titre s'y pose, l'indication part.

use egui::{Align2, Ui};
use svarog_timeline::Timecode;

use super::{Canvas, font, labeled};
use crate::domain::Scene;
use crate::window::hush::{self, Offer};
use crate::window::marks;
use crate::window::style::MUTED;

/// Ce que la timeline vide dit.
pub(super) const EMPTY: &str =
    "Glisse ici des vidéos, des sons ou des images, ou clique sur Importer… dans Médias";

/// L'indication, au milieu de la bande des pistes de `canvas`, si aucune
/// piste de `scene` ne porte de clip ni de titre.
pub(super) fn show(ui: &Ui, canvas: &Canvas, scene: &Scene) {
    let empty = scene
        .lanes()
        .iter()
        .all(|lane| lane.clips.items().is_empty() && lane.layers.items().is_empty());
    if !empty {
        return;
    }
    let at = canvas.area.x_range().center();
    let center = egui::pos2(at, canvas.lanes.center().y);
    // Bornée au temps : sur une fenêtre étroite, la phrase déborderait
    // sur les noms des pistes.
    let drawn =
        ui.painter_at(canvas.area)
            .text(center, Align2::CENTER_CENTER, EMPTY, font(), MUTED);
    labeled(ui, ui.id().with("vide"), drawn, EMPTY);
}

/// Les marqueurs, cet indice, les silences que `offer` propose (SV-429)
/// et la tête de lecture `playhead`, par-dessus les pistes, dans cet
/// ordre.
pub(super) fn overlay(
    ui: &Ui,
    canvas: &Canvas,
    scene: &Scene,
    (playhead, offer): (Timecode, Offer<'_>),
) {
    marks::show_markers(ui, canvas, scene);
    show(ui, canvas, scene);
    hush::show(ui, canvas, scene, offer);
    marks::show_playhead(ui, canvas, playhead);
}
