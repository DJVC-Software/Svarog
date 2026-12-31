//! Les préréglages gardés du panneau « Textes » (SV-473) : ceux qu'un
//! fournisseur a écrits dans le fil Générer et qu'on a gardés. Un clic
//! les pose sur les titres choisis de la timeline, en un seul pas
//! d'historique.

use egui::{Color32, RichText, Ui};

use super::super::grip::Hand;
use super::super::screen::Parts;
use super::super::style::{self, MUTED};
use super::super::{Ask, Window};
use crate::domain::{Call, Desk, Edit, Phase, Styling};

/// Le bouton qui pose un préréglage.
pub(in crate::window) const APPLY: &str = "Appliquer aux titres choisis";

/// Les préréglages `kept`, et celui qu'un clic demande de poser.
pub(super) fn show(ui: &mut Ui, kept: &[Styling], titles: usize) -> Option<Ask> {
    if kept.is_empty() {
        return None;
    }
    ui.add_space(12.0);
    ui.label(
        RichText::new("Préréglages gardés")
            .size(style::DETAIL)
            .color(MUTED),
    );
    let mut asked = None;
    for styling in kept {
        ui.horizontal(|ui| {
            swatch(ui, styling);
            ui.label(&styling.name);
            if apply(ui, titles).clicked() {
                asked = Some(Ask::Restyle(Box::new(styling.clone())));
            }
        });
    }
    asked
}

/// Le bouton qui pose un préréglage sur `titles` titres choisis ;
/// éteint sans titre choisi.
pub(in crate::window) fn apply(ui: &mut Ui, titles: usize) -> egui::Response {
    ui.add_enabled(titles > 0, egui::Button::new(APPLY))
        .on_disabled_hover_text("Choisir un ou plusieurs titres sur la timeline d'abord")
}

/// « Aa » dans la couleur du préréglage, sur son fond s'il en a un.
pub(in crate::window) fn swatch(ui: &mut Ui, styling: &Styling) {
    let ink = |color: svarog_timeline::Rgba| {
        Color32::from_rgba_unmultiplied(color.r, color.g, color.b, color.a)
    };
    let mut text = RichText::new("Aa").size(16.0).color(ink(styling.color));
    if styling.bold {
        text = text.strong();
    }
    if let Some(plate) = styling.plate {
        text = text.background_color(ink(plate.color));
    }
    ui.label(text);
}

/// Combien des clips et calques choisis sont des titres de la scène.
pub(in crate::window) fn titles(desk: &Desk, hand: &Hand) -> usize {
    let chosen = hand.chosen();
    let scene = desk.scene();
    let layers = scene.lanes().iter().flat_map(|lane| lane.layers.items());
    layers.filter(|block| chosen.contains(&block.id)).count()
}

/// Le panneau « Textes » des sources, les préréglages gardés du fil
/// Générer sous ses modèles.
pub(in crate::window) fn panel(ui: &mut Ui, desk: &Desk, parts: &Parts<'_>) -> Option<Ask> {
    let kept = parts
        .forge
        .as_deref()
        .map_or(&[][..], |forge| &forge.writer.kept);
    super::show(ui, kept, titles(desk, parts.hand))
}

impl Window {
    /// `styling` posé sur les titres choisis ; rien sans titre choisi.
    pub(in crate::window) fn restyle(&mut self, styling: &Styling) -> Option<Call> {
        let Phase::Attached(desk) = self.review.phase() else {
            return None;
        };
        let edit = Edit::style_titles(desk.scene(), &self.hand.chosen(), styling)?;
        self.review.propose(edit)
    }
}
