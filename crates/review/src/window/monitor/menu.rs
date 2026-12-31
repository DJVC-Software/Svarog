//! Le clic droit sur l'image du moniteur (SV-448) : « Enregistrer
//! l'image… » et « Copier les chapitres », les deux entrées du menu
//! Fichier qui concernent ce que le moniteur montre.
//!
//! **Sous le cadre du clip choisi** : la zone se déclare avant lui, et
//! egui donne un clic au dernier déclaré qui le prend ; poignées et
//! texte gardent les leurs.

use egui::{Rect, Sense, Ui, WidgetInfo, WidgetType};

use super::Ask;

/// Le nom de l'image du moniteur, que l'accessibilité lit — et une
/// épreuve, qui y fait son clic droit.
pub(in crate::window) const SCREEN: &str = "Moniteur";
/// L'entrée d'image.
pub(in crate::window) const SAVE: &str = "Enregistrer l'image…";
/// L'entrée des chapitres.
pub(in crate::window) const CHAPTERS: &str = "Copier les chapitres";

/// Le menu du clic droit sur `room` ; ce qu'une entrée choisie demande.
pub(super) fn offered(ui: &Ui, room: Rect) -> Option<Ask> {
    let response = ui.interact(room, ui.id().with("moniteur-menu"), Sense::click());
    response.widget_info(|| WidgetInfo::labeled(WidgetType::Other, true, SCREEN));
    let mut chosen = None;
    response.context_menu(|ui| {
        if ui.button(SAVE).clicked() {
            chosen = Some(Ask::SaveStill);
        }
        if ui.button(CHAPTERS).clicked() {
            chosen = Some(Ask::CopyChapters);
        }
    });
    chosen
}
