//! Le dessin de la page Convertisseur : la saisie, puis les conversions,
//! la plus récente en haut.

use egui::{Align, Color32, Key, Layout, ProgressBar, RichText, TextEdit, Ui};

use super::Converter;
use crate::convert::{Job, JobState};
use crate::tabs::network;
use crate::window::style;

const FAILED: Color32 = Color32::from_rgb(235, 110, 100);
const DONE: Color32 = Color32::from_rgb(79, 209, 165);

pub(super) fn page(ui: &mut Ui, converter: &mut Converter) {
    ui.add_space(8.0);
    ui.label(RichText::new("Convertisseur").size(20.0).strong());
    ui.label(
        RichText::new("Un lien TikTok, Instagram, X ou YouTube, rangé en média prêt à monter.")
            .color(style::MUTED),
    );
    ui.add_space(12.0);
    style::card().show(ui, |ui| {
        ui.set_width(ui.available_width());
        entry(ui, converter);
    });
    ui.add_space(12.0);
    style::card().show(ui, |ui| {
        ui.set_width(ui.available_width());
        ui.horizontal(|ui| {
            ui.label(RichText::new("Conversions").strong());
            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                if ui.button("Ouvrir le dossier").clicked() {
                    converter.reveal();
                }
            });
        });
        if converter.jobs.is_empty() {
            ui.label(RichText::new("Aucune pour l'instant.").color(style::MUTED));
        }
        let mut imported = None;
        for job in &converter.jobs {
            ui.separator();
            if let Some(file) = row(ui, job) {
                imported = Some(file);
            }
        }
        converter.imports.extend(imported);
    });
}

/// La saisie du lien et son lancement, par le bouton ou Entrée.
fn entry(ui: &mut Ui, converter: &mut Converter) {
    if converter.runner.is_none() {
        ui.label(RichText::new("Le dossier des conversions est inconnu.").color(FAILED));
        return;
    }
    let mut go = false;
    ui.horizontal(|ui| {
        let field = TextEdit::singleline(&mut converter.typed)
            .hint_text("Colle un lien…")
            .desired_width(ui.available_width() - 110.0);
        let response = ui.add(field);
        go = response.lost_focus() && ui.input(|input| input.key_pressed(Key::Enter));
        go |= ui.add(style::primary("Convertir")).clicked();
    });
    ui.checkbox(&mut converter.audio, "Le son seul, en MP3");
    if go {
        converter.submit(ui.ctx());
    }
    if let Some(refused) = &converter.refused {
        ui.label(RichText::new(refused).color(FAILED));
    }
}

/// Une conversion ; le fichier, si on vient de demander son import.
fn row(ui: &mut Ui, job: &Job) -> Option<std::path::PathBuf> {
    let mut imported = None;
    ui.horizontal(|ui| {
        let service = job.link.network.slug();
        network::mark(ui, service, network::tint(service));
        ui.label(RichText::new(job.link.network.name()).strong().color(DONE));
        ui.label(RichText::new(&job.link.url).color(style::MUTED));
    });
    match job.state() {
        JobState::Running(part) => {
            ui.horizontal(|ui| {
                ui.add(
                    ProgressBar::new(part)
                        .show_percentage()
                        .desired_width(260.0),
                );
                if ui.button("Arrêter").clicked() {
                    job.stop();
                }
            });
        }
        JobState::Done(file) => {
            ui.horizontal(|ui| {
                let name = file
                    .file_name()
                    .map(|name| name.to_string_lossy().into_owned());
                ui.label(name.unwrap_or_default());
                if ui.button("Importer dans le projet").clicked() {
                    imported = Some(file.clone());
                }
            });
        }
        JobState::Failed(message) => {
            ui.label(RichText::new(message).color(FAILED));
        }
        JobState::Stopped => {
            ui.label(RichText::new("Arrêtée.").color(style::MUTED));
        }
    }
    imported
}
