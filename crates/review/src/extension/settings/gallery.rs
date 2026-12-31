//! La galerie « Exemples » de Réglages › Extensions (SV-511) : les
//! exemples livrés avec Svarog, embarqués dans le binaire, chacun avec ce
//! qu'il fournit et un bouton qui l'installe. Installé, il arrive
//! désactivé comme toute extension.

use egui::{RichText, Ui};

use super::Catalog;
use super::row::provides;
use crate::extension::MANIFEST;
use crate::extension::install::{EXAMPLES, Source};
use crate::extension::manifest::Manifest;
use crate::window::style;

impl Catalog {
    /// Les exemples, un par ligne.
    pub(super) fn gallery(&mut self, ui: &mut Ui) {
        ui.label(RichText::new("Exemples").strong());
        ui.label(
            RichText::new("Livrés avec Svarog, pour voir ce qu'une extension sait faire.")
                .color(style::MUTED),
        );
        let mut chosen = None;
        for example in &EXAMPLES {
            let text = example
                .files
                .iter()
                .find(|(path, _)| *path == MANIFEST)
                .map(|(_, bytes)| String::from_utf8_lossy(bytes));
            let Some(Ok(manifest)) = text.map(|text| Manifest::parse(&text, example.name)) else {
                continue;
            };
            let installed = self.found.iter().any(|found| found.folder == example.name);
            if line(ui, &manifest, installed, self.manager.busy()) {
                chosen = Some(example.name);
            }
        }
        if let Some(name) = chosen {
            self.manager
                .install(Source::Example(name.to_owned()), false, ui.ctx());
        }
    }
}

/// La largeur des boutons de la galerie : celle du plus long libellé,
/// pour que les titres s'alignent d'une ligne à l'autre.
const BUTTON: f32 = 136.0;

/// La ligne d'un exemple ; vrai si on vient de cliquer Installer.
fn line(ui: &mut Ui, manifest: &Manifest, installed: bool, busy: bool) -> bool {
    ui.horizontal(|ui| {
        let (label, why) = if installed {
            ("Installé", "Déjà dans le dossier des extensions")
        } else {
            (
                "Installer l'exemple",
                "Le copie, désactivé, dans le dossier des extensions",
            )
        };
        let free = !installed && !busy;
        let button = ui
            .add_enabled(
                free,
                egui::Button::new(label).min_size(egui::vec2(BUTTON, 24.0)),
            )
            .on_hover_text(why)
            .on_disabled_hover_text(why);
        ui.vertical(|ui| {
            ui.label(format!("{} {}", manifest.title, manifest.version));
            ui.label(
                RichText::new(&manifest.description)
                    .color(style::MUTED)
                    .small(),
            );
            ui.label(
                RichText::new(provides(manifest))
                    .color(style::MUTED)
                    .small(),
            );
        });
        button.clicked()
    })
    .inner
}
