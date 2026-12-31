//! La section Extensions de Réglages (SV-407, ADR 0019) : chaque dossier
//! trouvé, sa commande exacte, et la case qui l'active.
//!
//! **La commande se montre telle qu'elle sera lancée**, un argument par
//! bloc, sans rien recoller : c'est ce que l'utilisateur approuve.
//!
//! **L'activation prend effet à l'ouverture d'un projet** : c'est là que la
//! fenêtre choisit de servir son projet en HTTP et lance les extensions.
//! La page le dit, plutôt que de relancer un serveur sous un projet ouvert.
//!
//! **Recharger** (SV-498) relit le dossier, puis demande à la fenêtre de
//! relancer les extensions actives du projet ouvert : l'auteur qui change
//! son code le voit sans relancer la fenêtre ; un connecteur activé se
//! branche à Diffusion, un désactivé s'en va (SV-507). Un manifeste modifié reste
//! inactif jusqu'à ce qu'on le réactive, comme partout (ADR 0019).

use std::path::PathBuf;

use egui::{Checkbox, Frame, Margin, RichText, Ui};

use super::catalog::{Found, scan};
use super::trust::Trust;
use crate::look::ACCENT;
use crate::window::style;

/// Le bouton qui relit le dossier et relance les extensions.
pub(crate) const RELOAD: &str = "Recharger";

/// Les extensions du dossier, et la confiance qu'on leur donne.
#[derive(Debug)]
pub struct Catalog {
    root: PathBuf,
    found: Vec<Found>,
    trust: Trust,
    /// Vrai si la confiance a changé depuis qu'elle a été rendue à écrire.
    changed: bool,
    /// Vrai si Recharger a été cliqué depuis que la fenêtre l'a lu.
    reloaded: bool,
    /// Combien d'extensions étaient actives au dernier Recharger.
    relaunched: Option<usize>,
}

impl Catalog {
    /// Les extensions du dossier `root`, et la confiance `trust` que le
    /// fichier gardait.
    #[must_use]
    pub fn new(root: PathBuf, trust: Trust) -> Self {
        let found = scan(&root);
        Self {
            root,
            found,
            trust,
            changed: false,
            reloaded: false,
            relaunched: None,
        }
    }

    /// Les extensions valides et activées sous leur manifeste actuel.
    #[must_use]
    pub fn actives(&self) -> Vec<Found> {
        self.found
            .iter()
            .filter(|found| self.trust.active(found))
            .cloned()
            .collect()
    }

    /// La confiance à écrire, si elle a changé depuis la dernière fois.
    pub fn take_trust(&mut self) -> Option<&Trust> {
        std::mem::take(&mut self.changed).then_some(&self.trust)
    }

    /// Les extensions actives à relancer, si Recharger a été cliqué depuis
    /// la dernière fois.
    pub fn take_reload(&mut self) -> Option<Vec<Found>> {
        std::mem::take(&mut self.reloaded).then(|| self.actives())
    }

    /// La section, dans une carte de Réglages.
    pub fn settings(&mut self, ui: &mut Ui) {
        style::heading(ui, "Extensions");
        ui.label(
            RichText::new(
                "Des programmes installés qui ajoutent des outils au montage. Une extension \
                 s'exécute avec tes droits : Svarog ne la confine pas. Active seulement \
                 celles dont tu connais l'auteur.",
            )
            .color(style::MUTED),
        );
        ui.label(
            RichText::new(format!("Dossier : {}", self.root.display()))
                .color(style::MUTED)
                .small(),
        );
        ui.add_space(8.0);
        if self.found.is_empty() {
            ui.label("Aucune extension dans ce dossier.");
        }
        let mut toggled = None;
        for (index, found) in self.found.iter().enumerate() {
            let active = self.trust.active(found);
            if row(ui, found, active) {
                toggled = Some((index, !active));
            }
            if self.trust.outdated(found) {
                let told = "Manifeste modifié depuis son activation : relis sa commande \
                            avant de la réactiver.";
                ui.label(RichText::new(told).color(style::TOLD));
            }
            ui.add_space(6.0);
        }
        if let Some((index, active)) = toggled
            && let Some(found) = self.found.get(index)
        {
            self.trust.set(found, active);
            self.changed = true;
        }
        self.footer(ui);
    }

    /// Ce qui prend effet quand, et de quoi relire le dossier et relancer.
    fn footer(&mut self, ui: &mut Ui) {
        ui.label(
            RichText::new(
                "Une extension activée se lance à la prochaine ouverture d'un projet ; son \
                 connecteur se branche à Diffusion dès Recharger.",
            )
            .color(style::MUTED),
        );
        ui.horizontal(|ui| {
            let help = "Relit le dossier et relance les extensions actives du projet ouvert \
                        et les connecteurs, leur code relu, sans relancer la fenêtre ; \
                        branche les connecteurs activés et retire les désactivés.";
            if ui.button(RELOAD).on_hover_text(help).clicked() {
                self.found = scan(&self.root);
                self.reloaded = true;
                self.relaunched = Some(self.actives().len());
            }
            if let Some(count) = self.relaunched {
                ui.label(RichText::new(relaunched(count)).color(style::MUTED));
            }
        });
    }
}

/// Ce que le dernier Recharger a trouvé d'actif : la fenêtre ne relance
/// que dans un projet servi pour ses extensions, la phrase n'en promet
/// donc pas plus.
fn relaunched(count: usize) -> String {
    match count {
        0 => "Dossier relu : aucune extension active.".to_owned(),
        1 => "Dossier relu : 1 extension active.".to_owned(),
        _ => format!("Dossier relu : {count} extensions actives."),
    }
}

/// La ligne de `found`, sa case cochée si `active` ; vrai si on l'a
/// cliquée.
fn row(ui: &mut Ui, found: &Found, active: bool) -> bool {
    Frame::new()
        .inner_margin(Margin::same(8))
        .fill(egui::Color32::from_gray(30))
        .corner_radius(6.0)
        .show(ui, |ui| {
            ui.set_min_width(ui.available_width());
            match &found.manifest {
                Ok(manifest) => {
                    let mut checked = active;
                    let label = format!("{} {}", manifest.title, manifest.version);
                    let clicked = ui.add(Checkbox::new(&mut checked, label)).changed();
                    if !manifest.description.is_empty() {
                        ui.label(RichText::new(&manifest.description).color(style::MUTED));
                    }
                    ui.label(RichText::new(provides(manifest)).color(style::MUTED));
                    command(ui, &manifest.command);
                    clicked
                }
                Err(reason) => {
                    ui.label(RichText::new(&found.folder).strong());
                    ui.label(RichText::new(format!("Refusée : {reason}")).color(style::TOLD));
                    false
                }
            }
        })
        .inner
}

/// Ce que l'extension fournit (SV-498), en une ligne.
fn provides(manifest: &super::manifest::Manifest) -> String {
    let mut parts = Vec::new();
    if manifest.tools {
        parts.push("outils de montage".to_owned());
    }
    if let Some(socket) = &manifest.connector {
        parts.push(format!("connecteur de publication « {} »", socket.name));
    }
    if let Some(pane) = &manifest.pane {
        let place = match pane.place {
            super::pane::Place::Tab => "onglet",
            super::pane::Place::Card => "carte",
        };
        parts.push(format!("{place} « {} »", pane.title));
    }
    format!("Fournit : {}", parts.join(" · "))
}

/// La commande, un argument par bloc, sans rien recoller.
fn command(ui: &mut Ui, command: &[String]) {
    ui.horizontal_wrapped(|ui| {
        ui.label(RichText::new("Commande :").color(style::MUTED));
        for arg in command {
            ui.label(RichText::new(arg).monospace().color(ACCENT));
        }
    });
}
