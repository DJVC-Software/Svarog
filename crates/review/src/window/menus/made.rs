//! Le sous-menu « Nouveau média généré… » du menu Fichier (SV-513) : les
//! générateurs des extensions actives, rangés par extension ; un clic pose
//! une recette à leurs valeurs par défaut, et le média entre dans la liste
//! des médias, d'où il se glisse sur la timeline.
//!
//! **Sans extension qui génère, l'entrée reste là, grisée**, et dit
//! pourquoi : on apprend qu'elle existe, et où l'obtenir.

use egui::containers::menu::SubMenuButton;
use egui::{Button, RichText, Ui};

use super::super::style::MUTED;
use super::Command;
use crate::domain::Edit;
use crate::extension::Maker;

/// Le libellé de l'entrée.
const NEW: &str = "Nouveau média généré…";
/// Pourquoi elle est grisée sans générateur.
const NONE: &str = "Aucune extension active n'apporte de générateur : Extensions, puis activer \
                    une extension qui en déclare";

/// Le sous-menu, grisé avec `montage` sans projet, ou sans générateur.
pub(super) fn generated(
    ui: &mut Ui,
    makers: &[Maker],
    montage: Result<(), &str>,
) -> Option<Command> {
    let refused = montage.err().or(makers.is_empty().then_some(NONE));
    if let Some(why) = refused {
        let none = ui.add_enabled(false, Button::new(NEW));
        none.on_disabled_hover_text(why);
        return None;
    }
    // « › » et non la flèche d'egui, que la police du système n'a pas
    // toujours (`help.rs`).
    let button = Button::new(NEW).right_text("›");
    let (_, inner) = SubMenuButton::from_button(button).ui(ui, |ui| {
        let mut chosen = None;
        let mut owner = None;
        for maker in makers {
            if owner != Some(maker.owner.as_str()) {
                owner = Some(maker.owner.as_str());
                ui.label(RichText::new(&maker.owner).color(MUTED).small());
            }
            let clicked = ui
                .button(&maker.spec.title)
                .on_hover_text(&maker.spec.description)
                .clicked();
            if clicked {
                let posed = Edit::pose_recipe(&maker.extension, &maker.spec.id);
                chosen = Some(Command::NewGenerated(Box::new(posed)));
            }
        }
        chosen
    });
    inner.and_then(|inner| inner.inner)
}
