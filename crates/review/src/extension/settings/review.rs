//! Les deux confirmations de Réglages › Extensions (SV-511) : avant
//! d'activer, ce que l'extension apporte, sa commande exacte, sa
//! provenance et les droits qu'elle aura ; avant de désinstaller, ce qui
//! sera effacé.
//!
//! **Activer ne part que d'ici** : la case ouvre la question, Activer y
//! répond. Une extension installée arrive désactivée (`install.rs`) ;
//! c'est ici qu'on la lit avant de lui faire confiance.

use egui::{Frame, Margin, RichText, Ui};

use super::Catalog;
use super::manage::Told;
use super::row::{command, provenance, provides};
use crate::window::style;

/// La question ouverte, et l'extension qu'elle concerne.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(super) enum Asking {
    Activate(String),
    Remove(String),
}

/// Ce qu'on a répondu.
enum Answer {
    Yes,
    No,
}

impl Catalog {
    /// La question ouverte sous la ligne de rang `index`, si elle la
    /// concerne.
    pub(super) fn asked_under(&mut self, ui: &mut Ui, index: usize) {
        let Some(found) = self.found.get(index) else {
            return;
        };
        let answer = match &self.asking {
            Some(Asking::Activate(name)) if *name == found.folder => {
                let origin = self.origins.get(index).and_then(Option::as_ref);
                panel(ui, |ui| activation(ui, found, &provenance(origin)))
            }
            Some(Asking::Remove(name)) if *name == found.folder => {
                panel(ui, |ui| removal(ui, found))
            }
            _ => None,
        };
        match answer {
            Some(Answer::Yes) => self.confirm(index),
            Some(Answer::No) => self.asking = None,
            None => {}
        }
    }

    /// La question tranchée : l'extension activée, ou désactivée et
    /// promise à l'effacement dès que la fenêtre aura arrêté son
    /// processus.
    fn confirm(&mut self, index: usize) {
        let (Some(asking), Some(found)) = (self.asking.take(), self.found.get(index)) else {
            return;
        };
        match asking {
            Asking::Activate(_) => self.trust.set(found, true),
            Asking::Remove(name) => {
                self.trust.set(found, false);
                self.manager.told = Some(Told::Done(format!("Désinstallation de « {name} »…")));
                self.doomed.0.push(name);
                self.reloaded = true;
            }
        }
        self.changed = true;
    }

    /// Efface les extensions désinstallées une fois que la fenêtre a
    /// relancé sans elles ; une qui ne s'efface pas encore (un fichier
    /// tenu, sous Windows) reste promise, et se retente.
    pub(super) fn sweep(&mut self) {
        if !self.doomed.1 {
            return;
        }
        let names = std::mem::take(&mut self.doomed.0);
        let mut said = Vec::new();
        for name in names {
            match self.manager.installer().remove(&name) {
                Ok(_) => said.push(Told::Done(format!("« {name} » désinstallée."))),
                Err(error) if self.root.join(&name).exists() => {
                    said.push(Told::Failed(error.to_string()));
                    self.doomed.0.push(name);
                }
                Err(error) => said.push(Told::Failed(error.to_string())),
            }
        }
        self.doomed.1 = !self.doomed.0.is_empty();
        self.manager.told = said.pop();
        self.rescan();
    }
}

/// Une question encadrée sous la ligne ; la réponse, si on vient d'en
/// donner une.
fn panel(ui: &mut Ui, inside: impl FnOnce(&mut Ui) -> Option<Answer>) -> Option<Answer> {
    Frame::new()
        .inner_margin(Margin::same(12))
        .stroke(egui::Stroke::new(1.0, style::EDGE))
        .corner_radius(6.0)
        .show(ui, |ui| {
            ui.set_min_width(ui.available_width());
            inside(ui)
        })
        .inner
}

fn activation(ui: &mut Ui, found: &crate::extension::Found, provenance: &str) -> Option<Answer> {
    let manifest = found.manifest.as_ref().ok()?;
    ui.label(RichText::new(format!("Activer « {} » ?", manifest.title)).strong());
    ui.label(provides(manifest));
    command(ui, &manifest.command);
    ui.label(RichText::new(provenance).color(style::MUTED));
    let rights = "Elle tournera avec tes droits : elle pourra lire, écrire et lancer ce que \
                  tu peux, et joindre le réseau. Svarog ne la confine pas.";
    ui.label(RichText::new(rights).color(style::TOLD));
    answers(ui, "Activer", true)
}

fn removal(ui: &mut Ui, found: &crate::extension::Found) -> Option<Answer> {
    let title = found
        .manifest
        .as_ref()
        .map_or(found.folder.as_str(), |manifest| manifest.title.as_str());
    ui.label(RichText::new(format!("Désinstaller « {title} » ?")).strong());
    let erased = format!(
        "Son processus s'arrête, puis son dossier est effacé : {}",
        found.dir.display()
    );
    ui.label(RichText::new(erased).color(style::MUTED));
    answers(ui, "Désinstaller", false)
}

/// Le bouton qui répond oui, plein s'il est l'action principale, et
/// Annuler.
fn answers(ui: &mut Ui, yes: &str, primary: bool) -> Option<Answer> {
    ui.horizontal(|ui| {
        let button = if primary {
            style::primary(yes)
        } else {
            egui::Button::new(yes)
        };
        if ui.add(button).clicked() {
            Some(Answer::Yes)
        } else {
            ui.button("Annuler").clicked().then_some(Answer::No)
        }
    })
    .inner
}
