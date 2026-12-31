//! Les filtres et l'ordre du tableau des posts (SV-437) ; le réseau se
//! choisit à son logo (SV-453).

use std::collections::BTreeSet;

use egui::{ComboBox, RichText, Ui};

use super::table::{Look, Rows, Sort};
use crate::insight::engine::Factor;
use crate::tabs::network;
use crate::window::style;

/// Les quatre filtres et l'ordre, sur une ligne.
pub(super) fn show(ui: &mut Ui, rows: &Rows<'_>, look: &mut Look) {
    let networks: BTreeSet<&str> = rows.samples.iter().map(|s| s.network.as_str()).collect();
    let series: BTreeSet<&str> = rows
        .samples
        .iter()
        .filter_map(|s| s.level(Factor::Series))
        .collect();
    ui.horizontal_wrapped(|ui| {
        networks_pick(ui, &mut look.network, &networks);
        let accounts = rows.accounts.iter().map(|a| (a.id.clone(), a.name.clone()));
        pick(ui, "Compte", &mut look.account, accounts);
        pick(
            ui,
            "Série",
            &mut look.series,
            series.iter().map(|s| ((*s).to_owned(), (*s).to_owned())),
        );
        period_and_sort(ui, look);
    });
}

/// La période et l'ordre du tableau.
fn period_and_sort(ui: &mut Ui, look: &mut Look) {
    for (days, name) in [
        (Some(7), "7 j"),
        (Some(30), "30 j"),
        (Some(90), "90 j"),
        (None, "Tout"),
    ] {
        if ui.selectable_label(look.days == days, name).clicked() {
            look.days = days;
        }
    }
    ui.add_space(12.0);
    ui.label(RichText::new("Trier par").color(style::MUTED));
    let sorts = [
        (Sort::Date, "Date"),
        (Sort::Relative, "×"),
        (Sort::Views, "Vues"),
        (Sort::Engagement, "Engagement"),
    ];
    for (sort, name) in sorts {
        if ui.selectable_label(look.sort == sort, name).clicked() {
            look.sort = sort;
        }
    }
}

/// Un menu « Tous » ou une valeur.
fn pick(
    ui: &mut Ui,
    name: &str,
    value: &mut Option<String>,
    choices: impl Iterator<Item = (String, String)>,
) {
    let choices: Vec<(String, String)> = choices.collect();
    let shown = value
        .as_ref()
        .and_then(|id| choices.iter().find(|(key, _)| key == id))
        .map_or_else(
            || format!("{name} : tous"),
            |(_, label)| format!("{name} : {label}"),
        );
    ComboBox::from_id_salt(("analyse-filtre", name))
        .selected_text(shown)
        .show_ui(ui, |ui| {
            ui.selectable_value(value, None, "Tous");
            for (key, label) in choices {
                ui.selectable_value(value, Some(key), label);
            }
        });
}

/// Le menu des réseaux, chacun précédé de son logo.
fn networks_pick(ui: &mut Ui, value: &mut Option<String>, networks: &BTreeSet<&str>) {
    let shown = value.as_deref().map_or_else(
        || "Réseau : tous".to_owned(),
        |n| format!("Réseau : {}", network::name(n)),
    );
    ui.horizontal(|ui| {
        ui.spacing_mut().item_spacing.x = 4.0;
        if let Some(service) = value.as_deref() {
            network::mark(ui, service, network::tint(service));
        }
        ComboBox::from_id_salt(("analyse-filtre", "Réseau"))
            .selected_text(shown)
            .show_ui(ui, |ui| {
                ui.selectable_value(value, None, "Tous");
                for service in networks {
                    ui.horizontal(|ui| {
                        network::mark(ui, service, network::tint(service));
                        let chosen = Some((*service).to_owned());
                        ui.selectable_value(value, chosen, network::name(service));
                    });
                }
            });
    });
}
