//! L'onglet « Catalogue » de Réglages › Extensions (SV-529) : les paquets
//! officiels, par rayon, avec leur taille, s'ils sont installés, et si une
//! version plus récente attend. Il remplace la galerie des exemples, qui
//! ne sont plus dans le binaire.
//!
//! **L'index ne se lit qu'à l'ouverture de l'onglet**, dans un fil, puis
//! sur « Relire le catalogue » : Svarog ne joint rien au démarrage.
//! Installer passe par le gestionnaire (`manage.rs`), comme une archive :
//! le paquet arrive éteint, et la case de l'onglet « Installées » montre
//! ce qu'il apporte avant de l'activer.

use std::sync::mpsc::{self, Receiver, TryRecvError};
use std::thread;

use egui::{Context, RichText, Ui};

use super::Catalog;
use crate::extension::install::Source;
use crate::extension::packages::{Category, Index, Package, PackageError, Packages, newer};
use crate::window::style;

/// Où en est la lecture de l'index.
#[derive(Debug)]
enum Reading {
    Idle,
    Running(Receiver<Result<Index, PackageError>>),
    Read(Index),
    Failed(String),
}

/// Le catalogue vu de Réglages.
#[derive(Debug)]
pub(super) struct Shop {
    packages: Packages,
    reading: Reading,
}

impl Shop {
    pub(super) const fn new(packages: Packages) -> Self {
        Self {
            packages,
            reading: Reading::Idle,
        }
    }

    /// L'index demandé dans un fil, qui réveille la fenêtre en rendant.
    fn ask(&mut self, ctx: &Context) {
        let (sender, done) = mpsc::channel();
        let (packages, ctx) = (self.packages.clone(), ctx.clone());
        thread::spawn(move || {
            // Une fenêtre fermée entre-temps n'attend plus l'index.
            let _ = sender.send(packages.read());
            ctx.request_repaint();
        });
        self.reading = Reading::Running(done);
    }

    /// Ce que le fil vient de rendre.
    fn settle(&mut self) {
        let Reading::Running(done) = &self.reading else {
            return;
        };
        self.reading = match done.try_recv() {
            Err(TryRecvError::Empty) => return,
            Ok(Ok(index)) => Reading::Read(index),
            Ok(Err(error)) => Reading::Failed(error.to_string()),
            Err(TryRecvError::Disconnected) => Reading::Failed("lecture interrompue".into()),
        };
    }
}

/// Ce qu'un paquet est sur ce poste.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum State {
    Absent,
    Current,
    Outdated,
}

impl Catalog {
    /// L'onglet : l'adresse lue, Relire, ce que fait le gestionnaire, puis
    /// les paquets par rayon.
    pub(super) fn shop(&mut self, ui: &mut Ui) {
        self.shop.settle();
        if matches!(self.shop.reading, Reading::Idle) {
            self.shop.ask(ui.ctx());
        }
        ui.label(
            RichText::new(format!(
                "Chaque fonction en plus se télécharge à la demande : Svarog reste léger. \
                 Catalogue : {}",
                self.shop.packages.address()
            ))
            .color(style::MUTED),
        );
        let running = matches!(self.shop.reading, Reading::Running(_));
        if ui
            .add_enabled(!running, egui::Button::new("Relire le catalogue"))
            .clicked()
        {
            self.shop.ask(ui.ctx());
        }
        self.manager.state(ui);
        ui.add_space(8.0);
        let chosen = match &self.shop.reading {
            Reading::Idle | Reading::Running(_) => {
                ui.label(RichText::new("Lecture du catalogue…").color(style::MUTED));
                None
            }
            Reading::Failed(text) => {
                ui.label(RichText::new(text).color(style::TOLD));
                None
            }
            Reading::Read(index) => self.shelves(ui, index),
        };
        if let Some((package, replace)) = chosen {
            self.manager
                .install(Source::Package(package), replace, ui.ctx());
        }
    }

    /// Les paquets de `index`, rayon par rayon ; celui qu'on vient de
    /// choisir, et s'il en remplace un.
    fn shelves(&self, ui: &mut Ui, index: &Index) -> Option<(Package, bool)> {
        if index.packages.is_empty() {
            ui.label("Le catalogue est vide.");
        }
        let mut chosen = None;
        for category in Category::ALL {
            let mut on_shelf = index
                .packages
                .iter()
                .filter(|package| package.category == category)
                .peekable();
            if on_shelf.peek().is_none() {
                continue;
            }
            ui.add_space(4.0);
            ui.label(RichText::new(category.title()).strong());
            for package in on_shelf {
                let state = self.state_of(package);
                if line(ui, package, state, self.manager.busy()) {
                    chosen = Some((package.clone(), state != State::Absent));
                }
            }
        }
        chosen
    }

    /// Ce que `package` est dans le dossier des extensions.
    fn state_of(&self, package: &Package) -> State {
        let found = self.found.iter().find(|found| found.folder == package.name);
        match found.map(|found| found.manifest.as_ref()) {
            None => State::Absent,
            Some(Ok(manifest)) if !newer(&package.version, &manifest.version) => State::Current,
            Some(_) => State::Outdated,
        }
    }
}

/// La largeur des boutons : celle du plus long libellé, pour que les
/// titres s'alignent d'une ligne à l'autre.
const BUTTON: f32 = 120.0;

/// La ligne d'un paquet ; vrai si on vient de cliquer son bouton.
fn line(ui: &mut Ui, package: &Package, state: State, busy: bool) -> bool {
    ui.horizontal(|ui| {
        let (label, why) = match state {
            State::Absent => (
                "Installer",
                "Le télécharge, vérifie son empreinte, et l'installe désactivé",
            ),
            State::Current => ("Installé", "Déjà dans le dossier des extensions, à jour"),
            State::Outdated => (
                "Mettre à jour",
                "Remplace la version installée, qui sera désactivée",
            ),
        };
        let free = state != State::Current && !busy;
        let button = ui
            .add_enabled(
                free,
                egui::Button::new(label).min_size(egui::vec2(BUTTON, 24.0)),
            )
            .on_hover_text(why)
            .on_disabled_hover_text(why);
        ui.vertical(|ui| {
            ui.label(format!("{} {}", package.title, package.version));
            ui.label(
                RichText::new(&package.description)
                    .color(style::MUTED)
                    .small(),
            );
            let said = format!("{} · {}", size(package.size), provides(&package.provides));
            ui.label(RichText::new(said).color(style::MUTED).small());
        });
        button.clicked()
    })
    .inner
}

/// `bytes` en Ko, ou en Mo avec une décimale.
fn size(bytes: u64) -> String {
    const MIB: u64 = 1024 * 1024;
    if bytes < MIB {
        format!("{} Ko", bytes.div_ceil(1024))
    } else {
        let tenths = bytes * 10 / MIB;
        format!("{},{} Mo", tenths / 10, tenths % 10)
    }
}

/// Les mots de `provides`, en français.
fn provides(words: &[String]) -> String {
    let said: Vec<&str> = words
        .iter()
        .map(|word| match word.as_str() {
            "tools" => "outils de montage",
            "connector" => "connecteur de publication",
            "panel" => "onglet ou carte",
            "generator" => "générateurs de médias",
            "effect" => "effets",
            "transition" => "transitions",
            other => other,
        })
        .collect();
    if said.is_empty() {
        "Fournit : rien de déclaré".to_owned()
    } else {
        format!("Fournit : {}", said.join(", "))
    }
}

#[cfg(test)]
mod tests {
    use super::size;

    #[test]
    fn a_size_is_said_in_kilobytes_then_megabytes() {
        assert_eq!(size(1), "1 Ko");
        assert_eq!(size(2048), "2 Ko");
        assert_eq!(size(3 * 1024 * 1024 + 512 * 1024), "3,5 Mo");
    }
}
