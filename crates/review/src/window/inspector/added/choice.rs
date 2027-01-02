//! La liste « Ajouter un effet » (SV-550) : la liste de l'inspecteur
//! (`dropdown.rs`), remplie des effets offerts rangés sous le nom de leur
//! paquet (`listed.rs`). Aucun effet n'y est pris d'avance.

use super::super::column;
use super::super::dropdown::Dropdown;
use super::ADD;
use super::listed;
use crate::extension::Offer;

/// Ce que le bouton montre : aucun effet n'est pris d'avance.
const CHOOSE: &str = "Choisir…";

/// Le choix qui ajoute un effet offert, sous la colonne des libellés ;
/// l'effet choisi.
pub(super) fn add<'a>(ui: &mut egui::Ui, offered: &[&'a Offer], open: bool) -> Option<&'a Offer> {
    ui.add_space(4.0);
    column::grid(ui, "ajouter-effet-extension", 2, |ui| {
        let named = column::label(ui, ADD);
        let list = Dropdown {
            id: egui::Id::new("ajouter-effet-extension"),
            shown: CHOOSE,
            label: named.id,
            width: ui.spacing().combo_width,
        };
        let chosen = ui
            .add_enabled_ui(open && !offered.is_empty(), |ui| {
                list.show(ui, |ui, choices| listed::grouped(ui, choices, offered))
            })
            .inner;
        ui.end_row();
        chosen
    })
}
