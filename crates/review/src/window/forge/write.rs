//! L'écriture dans l'onglet Générer (SV-473) : la chaîne dont les
//! exemples partent avec la demande, ses exemples (collés, ou importés
//! d'un `.txt` ou d'un `.md`), l'accroche du catalogue d'où l'on part, et
//! « Ce qui part », le texte exact que l'envoi portera.
//!
//! **Ce qui part se lit avant d'envoyer** : la fenêtre montre ce que
//! [`Forge::brief`] rend pour la demande tapée, la même fonction que
//! l'envoi, consignes, exemples et invite compris.

use std::fmt::Write as _;

use egui::{ComboBox, RichText, ScrollArea, TextEdit, Ui};

use super::super::style::{self, MUTED, TOLD};
use crate::forge::{BUDGET, Forge};
use crate::picker::Pick;

/// La hauteur au plus de la chaîne, des exemples et de ce qui part.
const HEIGHT: f32 = 380.0;
/// Le titre du dépliant qui montre la demande telle qu'elle part.
pub(in crate::window) const OUTGOING: &str = "Ce qui part";
/// Le bouton qui garde le texte collé comme exemple.
pub(in crate::window) const KEEP_EXAMPLE: &str = "Garder l'exemple";

/// La chaîne, ses exemples, l'accroche et ce qui part.
/// Le tout défile sous une hauteur bornée : le champ de la demande et
/// Envoyer restent en vue, quel que soit le nombre d'exemples.
pub(super) fn show(ui: &mut Ui, forge: &mut Forge) {
    picked(forge);
    ScrollArea::vertical()
        .id_salt("ecrire")
        .max_height(HEIGHT)
        .auto_shrink([false, true])
        .show(ui, |ui| {
            channel(ui, forge);
            if let Some(name) = forge.draft.writing.channel.clone() {
                examples(ui, forge, &name);
            }
            hook(ui, forge);
            outgoing(ui, forge);
        });
}

/// Les exemples que le sélecteur vient de rendre, gardés dans la chaîne.
fn picked(forge: &mut Forge) {
    let Some(((), paths)) = forge.writer.picker.take_all() else {
        return;
    };
    let Some(channel) = forge.draft.writing.channel.clone() else {
        return;
    };
    let said: Vec<String> = paths
        .iter()
        .map(|path| forge.writer.import_example(&channel, path))
        .collect();
    forge.told = Some(said.join(" ; "));
}

/// Le choix de la chaîne, et le nom d'une neuve.
fn channel(ui: &mut Ui, forge: &mut Forge) {
    let channels = forge.writer.channels();
    ui.horizontal(|ui| {
        ui.label(RichText::new("Chaîne").color(MUTED));
        let shown = forge
            .draft
            .writing
            .channel
            .clone()
            .unwrap_or_else(|| "aucune".into());
        ComboBox::from_id_salt("chaine-ecrire")
            .selected_text(shown)
            .show_ui(ui, |ui| {
                ui.selectable_value(&mut forge.draft.writing.channel, None, "aucune");
                for name in channels {
                    let value = Some(name.clone());
                    ui.selectable_value(&mut forge.draft.writing.channel, value, name);
                }
            });
        let edit = TextEdit::singleline(&mut forge.writer.naming).hint_text("Nouvelle chaîne");
        ui.add(edit.desired_width(120.0));
        let name = forge.writer.naming.trim().to_owned();
        if ui
            .add_enabled(!name.is_empty(), egui::Button::new("Créer"))
            .clicked()
        {
            forge.draft.writing.channel = Some(name);
            forge.writer.naming.clear();
        }
    });
}

/// Les exemples de `name`, le champ où en coller un, et l'import.
fn examples(ui: &mut Ui, forge: &mut Forge, name: &str) {
    let kept = forge
        .writer
        .pen
        .as_ref()
        .map(|pen| pen.examples(name))
        .unwrap_or_default();
    if kept.is_empty() {
        let said = "Aucun exemple : colle ou importe des textes que tu aimes.";
        ui.label(RichText::new(said).size(style::DETAIL).color(MUTED));
    }
    for example in &kept {
        ui.horizontal(|ui| {
            let size = example.text.chars().count();
            ui.label(RichText::new(format!("{} · {size} car.", example.file)).size(style::DETAIL));
            if ui.small_button("Retirer").clicked() {
                let removed = forge
                    .writer
                    .pen
                    .as_ref()
                    .map(|pen| pen.remove(name, &example.file));
                if let Some(Err(error)) = removed {
                    forge.told = Some(format!("non retiré : {error}"));
                }
            }
        });
    }
    let paste = TextEdit::multiline(&mut forge.writer.paste)
        .hint_text("Coller un ancien script, une légende…")
        .desired_rows(2)
        .desired_width(f32::INFINITY);
    ui.add(paste);
    ui.horizontal(|ui| {
        if ui.button(KEEP_EXAMPLE).clicked() {
            forge.told = Some(forge.writer.paste_example(name));
        }
        if ui.button("Importer .txt ou .md…").clicked() {
            forge.writer.picker.ask((), Pick::Writing, ui.ctx());
        }
    });
}

/// L'accroche du catalogue d'où la demande part.
fn hook(ui: &mut Ui, forge: &mut Forge) {
    let hooks = &forge.writer.catalog.hooks;
    if hooks.is_empty() {
        return;
    }
    let current = forge.draft.writing.hook.as_ref();
    let shown = current
        .and_then(|id| hooks.iter().find(|hook| hook.id == *id))
        .map_or_else(|| "aucune".to_owned(), |hook| hook.fr.name.clone());
    ui.horizontal(|ui| {
        ui.label(RichText::new("Partir d'une accroche").color(MUTED));
        ComboBox::from_id_salt("accroche-ecrire")
            .selected_text(shown)
            .show_ui(ui, |ui| {
                ui.selectable_value(&mut forge.draft.writing.hook, None, "aucune");
                for hook in hooks {
                    let value = Some(hook.id.clone());
                    ui.selectable_value(&mut forge.draft.writing.hook, value, &hook.fr.name)
                        .on_hover_text(&hook.fr.definition);
                }
            });
    });
}

/// Le dépliant « Ce qui part » : consignes, exemples et invite, tels que
/// l'envoi les portera.
fn outgoing(ui: &mut Ui, forge: &Forge) {
    egui::CollapsingHeader::new(OUTGOING)
        .id_salt("ce-qui-part")
        .show(ui, |ui| {
            let Ok(request) = forge.request() else {
                let said = "Écrire la demande pour voir ce qui part.";
                ui.label(RichText::new(said).color(MUTED));
                return;
            };
            let brief = forge.brief(&request);
            let mut shown = if brief.ask.system.is_empty() {
                brief.ask.prompt.clone()
            } else {
                format!("{}\n\n— Demande —\n{}", brief.ask.system, brief.ask.prompt)
            };
            if let Some(schema) = &brief.ask.schema {
                let pretty = serde_json::to_string_pretty(schema).unwrap_or_default();
                let _ = write!(
                    shown,
                    "\n\n— Réponse en JSON strict, selon ce schéma —\n{pretty}"
                );
            }
            ui.label(RichText::new(format!("Vers {}", request.provider)).size(style::DETAIL));
            // Tout le texte, sans défilement propre : celui du formulaire
            // suffit, et deux défilements imbriqués se disputent la molette.
            let text = TextEdit::multiline(&mut shown)
                .interactive(false)
                .code_editor();
            ui.add(text.desired_width(f32::INFINITY));
            if !brief.left_out.is_empty() {
                let said = format!(
                    "Au-delà de {BUDGET} caractères, ne partent pas : {}",
                    brief.left_out.join(", ")
                );
                ui.label(RichText::new(said).size(style::DETAIL).color(TOLD));
            }
        });
}
