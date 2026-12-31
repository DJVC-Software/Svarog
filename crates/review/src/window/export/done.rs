//! Le rendu fini, au pied du panneau d'export : le fichier écrit, sa
//! durée, les pistes séparées s'il y en a (SV-484), la couverture
//! (SV-488), puis `Publier` et
//! `Ouvrir le dossier`.

use std::path::{Path, PathBuf};

use egui::{Grid, Label, RichText, Ui};
use svarog_timeline::Timecode;

use super::super::style::{self, MUTED};
use super::{Exporter, PUBLISH, REVEAL, UNREVEALED};
use crate::domain::Output;

impl Exporter {
    /// Le fichier écrit, sa durée et ses pistes séparées, et `Ouvrir le
    /// dossier`, qui montre son dossier par le port.
    pub(super) fn done(
        &mut self,
        ui: &mut Ui,
        output: &Output,
        (duration, stems, cover): (Timecode, &[String], Option<&String>),
    ) {
        Grid::new("rendu")
            .num_columns(2)
            .spacing([12.0, 6.0])
            .show(ui, |ui| {
                ui.label(RichText::new("Sortie").color(MUTED));
                ui.add(Label::new(output.as_str()).wrap());
                ui.end_row();
                style::field(ui, "Durée", &duration.to_string());
                if !stems.is_empty() {
                    ui.label(RichText::new("Pistes séparées").color(MUTED));
                    ui.vertical(|ui| {
                        for stem in stems {
                            ui.add(Label::new(named(stem)).wrap());
                        }
                    });
                    ui.end_row();
                }
                if let Some(cover) = cover {
                    ui.label(RichText::new("Couverture").color(MUTED));
                    ui.add(Label::new(named(cover)).wrap());
                    ui.end_row();
                }
            });
        ui.horizontal(|ui| {
            if ui.add(style::primary(PUBLISH)).clicked() {
                self.published = Some(PathBuf::from(output.as_str()));
                self.open = false;
            }
            if ui.button(REVEAL).clicked() {
                self.said = self
                    .reveal
                    .reveal(output.folder())
                    .err()
                    .map(|error| format!("{UNREVEALED} : {error}"));
            }
        });
    }
}

/// Le nom du fichier d'une piste séparée ou de la couverture : son
/// dossier est celui de la sortie, écrit juste au-dessus.
fn named(stem: &str) -> String {
    Path::new(stem).file_name().map_or_else(
        || stem.to_owned(),
        |name| name.to_string_lossy().into_owned(),
    )
}
