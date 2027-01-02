//! Le menu du clic droit sur une coupe (SV-444) : les formes les plus
//! courantes, celle que la coupe porte allumée, et le retrait de sa
//! transition. Chaque entrée est un seul appel (`domain/edit/shape.rs`) ;
//! les autres formes sont au panneau « Transitions ».
//!
//! À plat plutôt qu'en sous-menu, comme les rampes de vitesse du menu d'un
//! clip (`menu.rs`) : la flèche d'un sous-menu d'egui manque à la police
//! de la fenêtre.

use egui::{Button, Response};
use svarog_timeline::TransitionKind;

use crate::window::shapes::{COMMON, name};

/// Le libellé du retrait.
const REMOVE: &str = "Retirer la transition";

/// Ce qu'une entrée du menu demande.
pub(super) enum Pick {
    /// Cette forme sur la coupe.
    Shape(TransitionKind),
    /// La transition de la coupe retirée.
    Remove,
}

/// Le menu du clic droit sur la coupe que `response` a dessinée, qui porte
/// `kind` ; ce que demande l'entrée qu'on vient de cliquer.
pub(super) fn show(response: &Response, kind: Option<&TransitionKind>) -> Option<Pick> {
    let mut chosen = None;
    response.context_menu(|ui| {
        for shape in COMMON {
            if ui
                .add(Button::selectable(kind == Some(&shape), name(&shape)))
                .clicked()
            {
                chosen = Some(Pick::Shape(shape));
            }
        }
        ui.separator();
        if ui
            .add_enabled(kind.is_some(), Button::new(REMOVE))
            .clicked()
        {
            chosen = Some(Pick::Remove);
        }
        if chosen.is_some() {
            ui.close();
        }
    });
    chosen
}
