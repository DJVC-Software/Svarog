//! Les cartes de l'étiquetage dans la vue Analyse (SV-438) : la niche de
//! chaque compte, ce que disent les étiquettes et d'où elles viennent, et
//! les deux gestes de l'étiquetage par l'agent.

use egui::{ComboBox, RichText, Ui};

use crate::buffer::Account;
use crate::insight::Archive;
use crate::insight::catalog::Catalog;
use crate::insight::guess::resolved;
use crate::insight::labels::{Axis, Source};
use crate::insight::places::NICHES;
use crate::tabs::Analytics;
use crate::tabs::network;
use crate::window::style;

/// Le bouton qui écrit le lot pour l'agent.
pub(super) const ASK: &str = "Faire étiqueter par l'agent";
/// Le bouton qui relit ses étiquettes.
pub(super) const READ: &str = "Relire les étiquettes de l'agent";

/// Les cartes de la niche des comptes et des étiquettes.
pub(super) fn show(ui: &mut Ui, analytics: &mut Analytics) {
    let accounts = analytics
        .survey
        .as_ref()
        .map(|survey| survey.accounts.clone())
        .unwrap_or_default();
    style::card().show(ui, |ui| {
        ui.set_min_width(ui.available_width());
        style::heading(ui, "Niche des comptes");
        niches(
            ui,
            &mut analytics.archive,
            &accounts,
            &analytics.lab.catalog,
        );
        let said = analytics.lab.refused.clone().unwrap_or_else(|| {
            format!("Ajoute ou complète des niches dans {NICHES} de ton dossier de données.")
        });
        let ink = if analytics.lab.refused.is_some() {
            style::TOLD
        } else {
            style::MUTED
        };
        ui.add_space(8.0);
        ui.label(RichText::new(said).size(style::DETAIL).color(ink));
    });
    ui.add_space(12.0);
    labels(ui, analytics, &accounts);
}

/// La carte des étiquettes et de l'étiquetage par l'agent.
fn labels(ui: &mut Ui, analytics: &mut Analytics, accounts: &[Account]) {
    style::card().show(ui, |ui| {
        ui.set_min_width(ui.available_width());
        style::heading(ui, "Étiquettes");
        sources(ui, &analytics.archive, &analytics.lab.catalog);
        ui.add_space(10.0);
        ui.horizontal(|ui| {
            if ui.button(ASK).clicked() {
                analytics.lab.write_batch(&analytics.archive, accounts);
            }
            if ui.button(READ).clicked() {
                analytics.lab.read_reply(&mut analytics.archive);
            }
        });
        if let Some((good, said)) = &analytics.lab.told {
            let ink = if *good { style::MUTED } else { style::TOLD };
            ui.add_space(6.0);
            ui.label(RichText::new(said).color(ink));
        }
    });
}

/// Une ligne par compte : son nom, son réseau, et le choix de sa niche.
fn niches(ui: &mut Ui, archive: &mut Archive, accounts: &[Account], catalog: &Catalog) {
    if accounts.is_empty() {
        ui.label(RichText::new("Aucun compte relevé pour l'instant.").color(style::MUTED));
        return;
    }
    egui::Grid::new("analyse-niches")
        .num_columns(3)
        .spacing([24.0, 8.0])
        .show(ui, |ui| {
            for account in accounts {
                ui.label(&account.name);
                network::badge(ui, &account.network);
                let chosen = archive.labels.niches.get(&account.id).cloned();
                let shown = chosen
                    .as_deref()
                    .and_then(|id| catalog.niche(Some(id)))
                    .map_or("Aucune", |niche| niche.fr.as_str());
                let mut picked = chosen.clone();
                ComboBox::from_id_salt(("niche", &account.id))
                    .selected_text(shown)
                    .show_ui(ui, |ui| {
                        ui.selectable_value(&mut picked, None, "Aucune");
                        for niche in &catalog.niches {
                            ui.selectable_value(&mut picked, Some(niche.id.clone()), &niche.fr);
                        }
                    });
                if picked != chosen {
                    archive.relabel(|labels| match picked {
                        Some(niche) => {
                            labels.niches.insert(account.id.clone(), niche);
                        }
                        None => {
                            labels.niches.remove(&account.id);
                        }
                    });
                }
                ui.end_row();
            }
        });
}

/// Le compte des étiquettes d'accroche par source : à la main, par
/// l'agent, devinées, sans.
fn sources(ui: &mut Ui, archive: &Archive, catalog: &Catalog) {
    let mut counts = [0_usize; 4];
    for entry in &archive.entries {
        let hook = resolved(archive, catalog, entry)
            .into_iter()
            .find(|(axis, _)| *axis == Axis::Hook);
        let rank = match hook.map(|(_, label)| label.source) {
            Some(Source::Hand) => 0,
            Some(Source::Agent) => 1,
            Some(Source::Guess) => 2,
            None => 3,
        };
        counts[rank] += 1;
    }
    let said = format!(
        "{} posts · accroche {} {} · {} {} · {} {} · sans {}",
        archive.entries.len(),
        Source::Hand.said(),
        counts[0],
        Source::Agent.said(),
        counts[1],
        Source::Guess.said(),
        counts[2],
        counts[3],
    );
    ui.label(RichText::new(said).color(style::MUTED));
}
