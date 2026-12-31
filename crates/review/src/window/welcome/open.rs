//! Le panneau de l'ouverture (SV-355, SV-376) : le fichier tapé, ou choisi
//! par `Parcourir…`, et le bouton qui l'ouvre ; Entrée l'ouvre aussi.

use egui::{Align, Key, Layout, RichText, TextEdit, Ui, vec2};

use super::{Pick, Welcome, browse};
use crate::domain::{Choice, ChoiceError};
use crate::window::style::{self, DETAIL, MUTED};

/// Le panneau ; le projet tapé, si « Ouvrir » ou Entrée vient de le
/// demander. `focus` donne le focus au fichier.
pub(super) fn panel(
    ui: &mut Ui,
    welcome: &mut Welcome,
    focus: bool,
) -> Option<Result<Choice, ChoiceError>> {
    let label = ui.label(RichText::new("Fichier").color(MUTED));
    let enter = ui.input(|input| input.key_pressed(Key::Enter));
    let clicked = ui
        .horizontal(|ui| {
            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                let button = style::primary("Ouvrir").min_size(vec2(112.0, 28.0));
                let clicked = ui.add(button).clicked();
                if browse(ui, &welcome.picker) {
                    welcome.picker.ask(Pick::Project, Pick::Project, ui.ctx());
                }
                let field = TextEdit::singleline(&mut welcome.file)
                    .margin(vec2(8.0, 4.0))
                    .hint_text("/chemin/du/projet.svarog");
                let typed = ui
                    .add(field.desired_width(ui.available_width()))
                    .labelled_by(label.id);
                if focus {
                    typed.request_focus();
                }
                clicked
            })
            .inner
        })
        .inner;
    ui.add_space(4.0);
    let hint = "Ou dépose un fichier .svarog n'importe où sur la fenêtre.";
    ui.label(RichText::new(hint).size(DETAIL).color(MUTED));
    let typed = !welcome.file.trim().is_empty();
    (clicked || (enter && typed)).then(|| Choice::open(&welcome.file))
}
