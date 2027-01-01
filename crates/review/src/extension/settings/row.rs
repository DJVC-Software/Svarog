//! La ligne d'une extension dans Réglages : sa case, ce qu'elle fournit,
//! sa commande exacte, sa provenance, et ses deux gestes, Mettre à jour
//! et Désinstaller (SV-511).

use egui::{Checkbox, Frame, Margin, RichText, Ui};

use super::Catalog;
use super::review::Asking;
use crate::extension::catalog::Found;
use crate::extension::install::Origin;
use crate::extension::manifest::Manifest;
use crate::extension::pane::Place;
use crate::look::ACCENT;
use crate::window::style;

/// Ce qu'on a fait sur une ligne.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Gesture {
    Toggle,
    Update,
    Remove,
}

/// Ce qu'une ligne montre.
struct Line<'a> {
    found: &'a Found,
    origin: Option<&'a Origin>,
    active: bool,
    /// Vrai si une installation ou une mise à jour tourne.
    busy: bool,
}

impl Catalog {
    /// Chaque extension trouvée, et la confirmation ouverte sous la
    /// sienne.
    pub(super) fn rows(&mut self, ui: &mut Ui) {
        if self.found.is_empty() {
            ui.label("Aucune extension dans ce dossier.");
        }
        let mut gesture = None;
        for index in 0..self.found.len() {
            let Some(found) = self.found.get(index) else {
                continue;
            };
            let line = Line {
                found,
                origin: self.origins.get(index).and_then(Option::as_ref),
                active: self.trust.active(found),
                busy: self.manager.busy() || self.doomed.0.contains(&found.folder),
            };
            if let Some(done) = row(ui, &line) {
                gesture = Some((index, done));
            }
            let outdated = self.trust.outdated(found);
            if outdated {
                let told = "Manifeste modifié depuis son activation : relis sa commande \
                            avant de la réactiver.";
                ui.label(RichText::new(told).color(style::TOLD));
            }
            self.asked_under(ui, index);
            ui.add_space(6.0);
        }
        if let Some((index, gesture)) = gesture {
            self.act(index, gesture, ui.ctx());
        }
    }

    fn act(&mut self, index: usize, gesture: Gesture, ctx: &egui::Context) {
        let Some(found) = self.found.get(index) else {
            return;
        };
        let name = found.folder.clone();
        match gesture {
            Gesture::Toggle if self.trust.active(found) => {
                self.trust.set(found, false);
                self.changed = true;
            }
            Gesture::Toggle => self.asking = Some(Asking::Activate(name)),
            Gesture::Update => self.manager.update(name, ctx),
            Gesture::Remove => self.asking = Some(Asking::Remove(name)),
        }
    }
}

/// La ligne de `line` ; le geste qu'on vient d'y faire.
fn row(ui: &mut Ui, line: &Line<'_>) -> Option<Gesture> {
    Frame::new()
        .inner_margin(Margin::same(8))
        .fill(egui::Color32::from_gray(30))
        .corner_radius(6.0)
        .show(ui, |ui| {
            ui.set_min_width(ui.available_width());
            let mut gesture = None;
            match &line.found.manifest {
                Ok(manifest) => {
                    let mut checked = line.active;
                    let label = format!("{} {}", manifest.title, manifest.version);
                    if ui.add(Checkbox::new(&mut checked, label)).changed() {
                        gesture = Some(Gesture::Toggle);
                    }
                    if !manifest.description.is_empty() {
                        ui.label(RichText::new(&manifest.description).color(style::MUTED));
                    }
                    ui.label(RichText::new(provides(manifest)).color(style::MUTED));
                    command(ui, &manifest.command);
                }
                Err(reason) => {
                    ui.label(RichText::new(&line.found.folder).strong());
                    ui.label(RichText::new(format!("Refusée : {reason}")).color(style::TOLD));
                }
            }
            ui.label(
                RichText::new(provenance(line.origin))
                    .color(style::MUTED)
                    .small(),
            );
            gestures(ui, line).or(gesture)
        })
        .inner
}

/// Mettre à jour et Désinstaller ; grisés pendant un travail, Mettre à
/// jour aussi sans provenance, et l'infobulle dit pourquoi.
fn gestures(ui: &mut Ui, line: &Line<'_>) -> Option<Gesture> {
    ui.horizontal(|ui| {
        let can_update = !line.busy && line.origin.is_some();
        let why = match line.origin {
            Some(Origin::Git(_)) => "Avance son dépôt par git pull --ff-only",
            Some(_) => "La réinstalle depuis sa source enregistrée",
            None => "Posée à la main : rien d'où la mettre à jour",
        };
        let update = ui.add_enabled(can_update, egui::Button::new("Mettre à jour"));
        let update = update.on_hover_text(why).on_disabled_hover_text(why);
        let remove = ui.add_enabled(!line.busy, egui::Button::new("Désinstaller…"));
        if update.clicked() {
            Some(Gesture::Update)
        } else {
            remove.clicked().then_some(Gesture::Remove)
        }
    })
    .inner
}

/// D'où vient l'extension, en une ligne.
pub(super) fn provenance(origin: Option<&Origin>) -> String {
    origin.map_or_else(
        || "Provenance : posée à la main dans le dossier".to_owned(),
        |origin| format!("Provenance : {}", origin.describe()),
    )
}

/// Ce que l'extension fournit (SV-498), en une ligne ; la ligne de la
/// liste, la question d'activation et la galerie la disent pareil.
///
/// Un générateur dit qui le lance (ADR 0022, SV-518) : l'activer est le
/// seul geste qui autorise un agent à faire tourner un programme
/// d'extension, et la ligne le dit là où l'on coche.
pub(super) fn provides(manifest: &Manifest) -> String {
    let mut parts = Vec::new();
    if manifest.tools {
        parts.push("outils de montage".to_owned());
    }
    if let Some(socket) = &manifest.connector {
        parts.push(format!("connecteur de publication « {} »", socket.name));
    }
    if let Some(pane) = &manifest.pane {
        let place = match pane.place {
            Place::Tab => "onglet",
            Place::Card => "carte",
        };
        parts.push(format!("{place} « {} »", pane.title));
    }
    if !manifest.generators.is_empty() {
        parts.push(format!(
            "{} générateur(s) de médias, que le serveur de Svarog lance à la demande \
             d'une recette, d'un agent comme de la fenêtre",
            manifest.generators.len()
        ));
    }
    if !manifest.effects.is_empty() {
        let titles: Vec<String> = manifest
            .effects
            .iter()
            .map(|e| format!("« {} »", e.title))
            .collect();
        parts.push(format!("effets {}", titles.join(", ")));
    }
    format!("Fournit : {}", parts.join(" · "))
}

/// La commande, un argument par bloc, sans rien recoller.
pub(super) fn command(ui: &mut Ui, command: &[String]) {
    // Une extension qui n'apporte que des effets n'a pas de commande (SV-510).
    if command.is_empty() {
        return;
    }
    ui.horizontal_wrapped(|ui| {
        ui.label(RichText::new("Commande :").color(style::MUTED));
        for arg in command {
            ui.label(RichText::new(arg).monospace().color(ACCENT));
        }
    });
}
