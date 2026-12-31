//! Les graphiques de la Vue d'ensemble (SV-425) : le choix de la mesure et
//! du découpage, puis la courbe dans le temps, les barres par compte, la
//! répartition de l'engagement et les meilleurs posts, tous sur la période
//! de la page. Sans post sur la période, une carte le dit à leur place.
//!
//! **Chaque compte garde sa teinte** d'un graphique à l'autre : celle de
//! son réseau, éclaircie ou foncée pour le deuxième compte d'un même
//! réseau, et toujours son nom à côté.

use egui::{Color32, RichText, Sense, Ui, vec2};

use super::curve::{self, Curve, Mark, Series};
use super::{bars, posts, share, words};
use crate::buffer::{Account, Daily, Harvest, Measure, Period, Survey, daily, sum};
use crate::look::ACCENT;
use crate::tabs::network;
use crate::window::style;

/// Les mesures, dans l'ordre du sélecteur.
const MEASURES: [Measure; 5] = [
    Measure::Views,
    Measure::Reactions,
    Measure::Comments,
    Measure::Shares,
    Measure::Engagement,
];
/// Ce que dit la page quand la période n'a aucun post.
const EMPTY: &str = "Pas encore de post sur la période";

/// Ce que les graphiques montrent : la mesure, et le total ou chaque
/// compte.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub(super) struct Choice {
    pub measure: Measure,
    pub split: bool,
}

/// Les graphiques de `period`, tirés de `survey`, et sur la courbe les
/// ruptures de régime `marks` (SV-461).
pub(super) fn show(
    ui: &mut Ui,
    (survey, period): (&Survey, Period),
    choice: &mut Choice,
    marks: &[Mark],
) {
    let daily = daily(survey, period);
    if sum(&daily.total).posts == 0 {
        style::card().show(ui, |ui| {
            ui.set_min_width(ui.available_width());
            style::heading(ui, "Au fil des jours");
            ui.label(RichText::new(EMPTY).color(style::MUTED));
        });
        return;
    }
    selector(ui, choice);
    ui.add_space(8.0);
    style::card().show(ui, |ui| {
        ui.set_min_width(ui.available_width());
        style::heading(ui, &format!("{} par jour", words::name(choice.measure)));
        let mut curve = plotted(survey, &daily, *choice);
        curve.marks = marks;
        if curve.series.len() > 1 {
            ui.horizontal_wrapped(|ui| {
                for series in &curve.series {
                    keyed(ui, series.color, &series.name);
                    ui.add_space(8.0);
                }
            });
            ui.add_space(4.0);
        }
        curve::show(ui, &curve);
    });
    ui.add_space(12.0);
    ui.columns(2, |columns| {
        if let [left, right] = columns {
            bars::show(left, survey, &daily, choice.measure);
            share::show(right, &sum(&daily.total));
        }
    });
    ui.add_space(12.0);
    posts::show(ui, survey, period);
}

/// Le choix de la mesure, puis du total ou de chaque compte.
fn selector(ui: &mut Ui, choice: &mut Choice) {
    ui.horizontal(|ui| {
        for measure in MEASURES {
            ui.selectable_value(&mut choice.measure, measure, words::name(measure));
        }
        ui.add_space(16.0);
        ui.selectable_value(&mut choice.split, false, "Total");
        ui.selectable_value(&mut choice.split, true, "Par compte");
    });
}

/// Les séries de la courbe : le total, ou chaque compte qui a publié.
fn plotted<'a>(survey: &Survey, daily: &'a Daily, choice: Choice) -> Curve<'a> {
    let measure = choice.measure;
    let values = |days: &[Harvest]| days.iter().map(|day| measure.of(day)).collect();
    let series = if choice.split {
        survey
            .accounts
            .iter()
            .zip(&daily.accounts)
            .enumerate()
            .filter(|(_, (_, days))| sum(days).posts > 0)
            .map(|(index, (account, days))| Series {
                name: account.name.clone(),
                color: hue(&survey.accounts, index),
                values: values(days),
            })
            .collect()
    } else {
        vec![Series {
            name: "Total".to_owned(),
            color: ACCENT,
            values: values(&daily.total),
        }]
    };
    Curve {
        days: &daily.days,
        series,
        measure,
        filled: !choice.split,
        marks: &[],
    }
}

/// La teinte du compte `index` : celle de son réseau, nuancée selon son
/// rang parmi les comptes du même réseau.
pub(super) fn hue(accounts: &[Account], index: usize) -> Color32 {
    let Some(account) = accounts.get(index) else {
        return style::MUTED;
    };
    let tint = network::tint(&account.network);
    let before = accounts
        .iter()
        .take(index)
        .filter(|other| other.network == account.network)
        .count();
    match before % 3 {
        0 => tint,
        1 => tint.lerp_to_gamma(Color32::WHITE, 0.45),
        _ => tint.lerp_to_gamma(Color32::BLACK, 0.35),
    }
}

/// Une entrée de légende : la pastille de `color`, puis `text`.
pub(super) fn keyed(ui: &mut Ui, color: Color32, text: &str) {
    ui.horizontal(|ui| {
        ui.spacing_mut().item_spacing.x = 6.0;
        dot(ui, color);
        ui.label(text);
    });
}

/// La pastille de `color`.
pub(super) fn dot(ui: &mut Ui, color: Color32) {
    let (rect, _) = ui.allocate_exact_size(vec2(10.0, 10.0), Sense::hover());
    ui.painter().circle_filled(rect.center(), 5.0, color);
}
