//! Les statistiques détaillées d'un post dans son détail (SV-440) : ce
//! que l'export de son réseau a dit, et ce que ce réseau ne donne pas.

use egui::{Grid, RichText, Ui};

use super::super::figures::{count, percent};
use super::named::times;
use crate::insight::engine::{Sample, Seen};
use crate::insight::watch::{Signal, Watch, offered};
use crate::tabs::network;
use crate::window::style;

/// Le bloc du post `sample`.
pub(super) fn show(ui: &mut Ui, watch: Option<&Watch>, sample: &Sample) {
    let (key, service) = (sample.key.as_str(), sample.network.as_str());
    style::heading(ui, "Statistiques du réseau");
    let name = network::name(service);
    let offers = offered(service);
    let muted = |text: String| RichText::new(text).size(style::DETAIL).color(style::MUTED);
    if offers.is_empty() {
        let said = format!(
            "{name} ne donne pas d'export que Svarog lise : durée vue, pourcentage vu et sources \
             de trafic restent inconnus."
        );
        ui.label(muted(said));
        return;
    }
    let Some(watch) = watch.filter(|watch| !watch.is_empty()) else {
        let said = format!(
            "Pas encore de statistiques pour ce post : importe l'export de {name} dans \
             « Statistiques des réseaux »."
        );
        ui.label(muted(said));
        return;
    };
    known(ui, watch, key, service);
    relative(ui, &sample.seen);
}

/// Le % vu à durée égale et la part restée après l'accroche, face à
/// l'ordinaire du compte (SV-460).
fn relative(ui: &mut Ui, seen: &Seen) {
    let lines = [
        ("% vu, à durée égale", seen.relative),
        ("Restés après l'accroche", seen.held),
    ];
    for (name, value) in lines {
        if let Some(value) = value {
            let said = format!("{name} : {} de ton ordinaire", times(value));
            ui.label(RichText::new(said).size(style::DETAIL).color(style::MUTED));
        }
    }
}

/// Ce que l'export a dit du post, et ce que son réseau ne donne pas.
fn known(ui: &mut Ui, watch: &Watch, key: &str, service: &str) {
    let offers = offered(service);
    Grid::new(("analyse-statistiques", key))
        .num_columns(2)
        .spacing([12.0, 4.0])
        .show(ui, |ui| {
            for signal in Signal::ALL {
                if offers.contains(&signal) || watch.has(signal) {
                    ui.label(RichText::new(signal.name()).color(style::MUTED));
                    ui.label(value(watch, signal));
                    ui.end_row();
                }
            }
        });
    let missing: Vec<String> = Signal::ALL
        .into_iter()
        .filter(|signal| !offers.contains(signal) && !watch.has(*signal))
        .map(|signal| signal.name().to_lowercase())
        .collect();
    if !missing.is_empty() {
        let said = format!(
            "{} n'en donne pas : {}.",
            network::name(service),
            missing.join(", ")
        );
        ui.label(RichText::new(said).size(style::DETAIL).color(style::MUTED));
    }
}

/// La valeur d'un signal, écrite à la française ; un tiret si l'export
/// ne l'a pas dite.
fn value(watch: &Watch, signal: Signal) -> String {
    let said = match signal {
        Signal::Seconds => watch.seconds.map(seconds),
        Signal::Percent => watch.percent.map(percent),
        Signal::Chose => watch.chose.map(percent),
        Signal::Skip => watch.skip.map(percent),
        Signal::Hold => watch.hold.map(percent),
        Signal::Completion => watch.completion.map(percent),
        Signal::Rewatch => watch.rewatch.map(|v| format!("{v:.2}").replace('.', ",")),
        Signal::Followers => watch.followers.map(count),
        Signal::Sources => (!watch.sources.is_empty()).then(|| sources(watch)),
    };
    said.unwrap_or_else(|| "—".to_owned())
}

/// Une durée : « 8,4 s », « 1:05 ».
fn seconds(value: f64) -> String {
    if value < 60.0 {
        return format!("{value:.1}\u{a0}s").replace('.', ",");
    }
    let total = whole_seconds(value);
    format!("{}:{:02}", total / 60, total % 60)
}

#[expect(
    clippy::cast_possible_truncation,
    clippy::cast_sign_loss,
    reason = "une durée vue positive, de quelques minutes"
)]
const fn whole_seconds(value: f64) -> u64 {
    value.round() as u64
}

/// Les sources, de la plus forte à la plus faible.
fn sources(watch: &Watch) -> String {
    let mut sorted = watch.sources.clone();
    sorted.sort_by(|a, b| b.1.total_cmp(&a.1));
    let said: Vec<String> = sorted
        .iter()
        .map(|(name, share)| format!("{name} {}", percent(*share)))
        .collect();
    said.join(" · ")
}
