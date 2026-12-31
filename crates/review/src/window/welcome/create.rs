//! Le panneau du projet neuf (SV-355, SV-415) : le cadre en cartes, le nom
//! et la cadence, le dossier, puis « Créer », éteint tant que le domaine
//! refuse le choix, la raison écrite à côté ; allumé, c'est le fichier qui
//! sera écrit qui s'y lit. Entrée crée, comme le clic.

use std::path::Path;

use egui::{Align, Key, Layout, RichText, TextEdit, Ui, vec2};

use super::{Pick, Welcome, browse, presets, words};
use crate::domain::{Cadence, Choice, ChoiceError};
use crate::window::style::{self, MUTED, TOLD};

/// Le titre d'un champ, au-dessus de lui.
fn caption(ui: &mut Ui, text: &str) -> egui::Response {
    ui.label(RichText::new(text).color(MUTED))
}

/// Le panneau ; le projet neuf, si « Créer » ou Entrée vient de le
/// demander. `focus` donne le focus au nom.
pub(super) fn panel(
    ui: &mut Ui,
    welcome: &mut Welcome,
    focus: bool,
) -> Option<Result<Choice, ChoiceError>> {
    caption(ui, "Format");
    presets::cards(ui, &mut welcome.format);
    ui.add_space(4.0);
    let width = ui.available_width();
    ui.horizontal_top(|ui| {
        ui.vertical(|ui| {
            ui.set_width((width * 0.55).max(160.0));
            let label = caption(ui, "Nom");
            let field = TextEdit::singleline(&mut welcome.name).margin(vec2(8.0, 4.0));
            let named = ui
                .add(field.desired_width(f32::INFINITY))
                .labelled_by(label.id);
            if focus {
                named.request_focus();
            }
        });
        ui.add_space(16.0);
        ui.vertical(|ui| {
            caption(ui, "Cadence");
            cadences(ui, &mut welcome.cadence);
        });
    });
    ui.add_space(8.0);
    folder(ui, welcome);
    ui.add_space(16.0);
    footer(ui, welcome)
}

/// Les cadences, en boutons côte à côte, la choisie allumée.
fn cadences(ui: &mut Ui, chosen: &mut Cadence) {
    ui.horizontal(|ui| {
        ui.spacing_mut().item_spacing.x = 4.0;
        for cadence in Cadence::ALL {
            let label = format!("{} i/s", cadence.fps());
            let button =
                egui::Button::selectable(*chosen == cadence, label).min_size(vec2(56.0, 28.0));
            if ui.add(button).clicked() {
                *chosen = cadence;
            }
        }
    });
}

/// Le dossier, tapé ou choisi par `Parcourir…`.
fn folder(ui: &mut Ui, welcome: &mut Welcome) {
    let label = caption(ui, "Dossier");
    ui.horizontal(|ui| {
        ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
            if browse(ui, &welcome.picker) {
                welcome.picker.ask(Pick::Folder, Pick::Folder, ui.ctx());
            }
            let field = TextEdit::singleline(&mut welcome.folder).margin(vec2(8.0, 4.0));
            ui.add(field.desired_width(ui.available_width()))
                .labelled_by(label.id);
        });
    });
}

/// « Créer », et à sa gauche le fichier qui sera écrit, ou ce qui l'en
/// empêche.
fn footer(ui: &mut Ui, welcome: &Welcome) -> Option<Result<Choice, ChoiceError>> {
    let (name, folder) = (&welcome.name, &welcome.folder);
    let judged = Choice::create(name, folder, welcome.format, welcome.cadence);
    let enter = ui.input(|input| input.key_pressed(Key::Enter));
    let clicked = ui
        .horizontal(|ui| {
            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                let button = style::primary("Créer").min_size(vec2(120.0, 32.0));
                let mut created = ui.add_enabled(judged.is_ok(), button);
                if let Err(refused) = &judged {
                    created = created.on_disabled_hover_text(refused.to_string());
                }
                let clicked = created.clicked();
                let said = match &judged {
                    Ok(choice) => {
                        let file = Path::new(choice.path().as_str());
                        let home = welcome.home.as_deref();
                        let shown = words::abbreviated(file, home);
                        RichText::new(format!("{shown}  ·  Entrée pour créer")).color(MUTED)
                    }
                    Err(refused) => RichText::new(refused.to_string()).color(TOLD),
                };
                ui.add(egui::Label::new(said).truncate());
                clicked
            })
            .inner
        })
        .inner;
    (clicked || (enter && judged.is_ok())).then_some(judged)
}
