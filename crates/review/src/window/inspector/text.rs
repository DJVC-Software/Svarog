//! Les cartes d'un titre choisi (SV-423, SV-427) : « Style du texte », ses modèles en
//! vignettes, son gras et son placement, chacun d'un clic ; « Habillage »,
//! son corps, son ombre, son interligne et la marge de son fond, glissés
//! comme toute section de l'inspecteur (`dial.rs`, guide de design § 9).
//! « Animation », l'entrée et la sortie en vignettes jouées au survol
//! (`text/moves.rs`). Chaque geste part en un seul
//! `text_layer_edit { op: "update" }` (`domain/edit/dress.rs`).
//!
//! **Les vignettes se dessinent dans le style même du modèle**, calculé
//! par le domaine sur un « Aa » de vignette (`text/thumb.rs`) : les
//! couleurs viennent de `TextPreset::apply`, aucune n'est écrite ici.
//!
//! **Aucun modèle n'est montré choisi** : un calque ne dit pas lequel
//! l'habille, seulement ce qu'il en a gardé.

mod cue;
mod finish;
mod moves;
pub(in crate::window) mod thumb;

use egui::{Button, Ui, vec2};
use svarog_timeline::{Placement, TextMotion, TextPreset};

use super::column;
use super::dial::Held;
use super::fold::fold;
use super::sheet::Layer;
use crate::domain::{Dress, Edit, Knobs};

/// Les placements, dans l'ordre de l'image, et leur libellé.
const PLACEMENTS: [(Placement, &str); 5] = [
    (Placement::Top, "Haut"),
    (Placement::UpperThird, "Tiers sup."),
    (Placement::Center, "Centre"),
    (Placement::LowerThird, "Tiers inf."),
    (Placement::Bottom, "Bas"),
];

/// La hauteur d'un bouton de la carte, en points (guide § 5).
const TARGET: f32 = 24.0;

/// Les cartes « Style du texte » et « Habillage » du calque `layer` ; l'écriture
/// qu'un clic ou un glissé relâché demande.
pub(super) fn show(ui: &mut Ui, layer: &Layer<'_>) -> Option<Edit> {
    let title = layer.block.title.as_ref();
    let bold = title.is_some_and(|it| it.bold);
    let placement = title.and_then(|it| it.placement);
    let dressed = fold(ui, "Style du texte", |ui| {
        ui.add_enabled_ui(layer.free, |ui| card(ui, bold, placement))
            .inner
    });
    let held = Held {
        clip: &layer.block.id,
        value: title.map_or(Knobs::NEUTRAL, |it| it.knobs),
        open: layer.free,
        marks: &[],
    };
    let id = &layer.block.id;
    let knobs = finish::show(ui, &held).and_then(|knobs| Edit::finish(layer.scene, id, knobs));
    let dressed = dressed.and_then(|dress| Edit::dress(layer.scene, id, dress));
    let motion = title.map_or_else(TextMotion::default, |it| it.motion);
    let moved = moves::show(ui, (id, motion), layer.free && title.is_some())
        .and_then(|motion| Edit::animate(layer.scene, id, motion));
    dressed.or(knobs).or(moved)
}

/// Les vignettes, le gras et le placement ; ce qu'un clic demande.
fn card(ui: &mut Ui, bold: bool, placement: Option<Placement>) -> Option<Dress> {
    let mut asked = None;
    ui.horizontal_wrapped(|ui| {
        ui.spacing_mut().item_spacing = vec2(8.0, 8.0);
        for preset in TextPreset::ALL {
            if thumb::show(ui, preset).clicked() {
                asked = Some(Dress::Preset(preset));
            }
        }
    });
    ui.add_space(8.0);
    column::grid(ui, "texte", 2, |ui| {
        column::label(ui, "Graisse");
        let toggle = Button::selectable(bold, "Gras").min_size(vec2(56.0, TARGET));
        if ui.add(toggle).clicked() {
            asked = Some(Dress::Bold(!bold));
        }
        ui.end_row();
        column::label(ui, "Position");
        ui.end_row();
    });
    ui.horizontal_wrapped(|ui| {
        ui.spacing_mut().item_spacing = vec2(4.0, 4.0);
        for (place, label) in PLACEMENTS {
            let button = Button::selectable(placement == Some(place), label);
            if ui.add(button.min_size(vec2(0.0, TARGET))).clicked() {
                asked = Some(Dress::Placement(place));
            }
        }
    });
    asked
}
