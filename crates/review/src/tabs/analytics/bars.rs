//! Les barres par compte (SV-425) : chaque compte sur la mesure choisie,
//! du plus fort au plus faible, à la teinte de son réseau, sa valeur au
//! bout. Un compte sans post sur la période garde sa ligne, à zéro.

use egui::{Align, Color32, CornerRadius, Label, Layout, Rect, RichText, Sense, Ui, vec2};

use super::{charts, words};
use crate::buffer::{Daily, Measure, Survey, sum};
use crate::tabs::network;
use crate::window::style;

/// La largeur du nom d'un compte, et celle de sa valeur.
const NAME: f32 = 210.0;
const VALUE: f32 = 96.0;
/// La hauteur d'une ligne, et celle de sa barre.
const ROW: f32 = 28.0;
const BAR: f32 = 12.0;

/// Une barre : un compte, sa teinte et sa valeur.
struct Bar<'a> {
    name: &'a str,
    network: &'a str,
    color: Color32,
    value: f64,
}

/// La carte des barres.
pub(super) fn show(ui: &mut Ui, survey: &Survey, daily: &Daily, measure: Measure) {
    let mut rows: Vec<Bar<'_>> = survey
        .accounts
        .iter()
        .zip(&daily.accounts)
        .enumerate()
        .map(|(index, (account, days))| Bar {
            name: &account.name,
            network: &account.network,
            color: charts::hue(&survey.accounts, index),
            value: measure.of(&sum(days)),
        })
        .collect();
    rows.sort_by(|a, b| b.value.total_cmp(&a.value));
    let top = rows.first().map_or(0.0, |bar| bar.value);
    style::card().show(ui, |ui| {
        ui.set_min_width(ui.available_width());
        style::heading(ui, &format!("{} par compte", words::name(measure)));
        for bar in &rows {
            row(ui, bar, top, measure);
        }
    });
}

/// La ligne d'un compte : sa pastille et son nom, sa barre, sa valeur.
fn row(ui: &mut Ui, bar: &Bar<'_>, top: f64, measure: Measure) {
    let size = vec2(ui.available_width(), ROW);
    ui.allocate_ui_with_layout(size, Layout::left_to_right(Align::Center), |ui| {
        ui.allocate_ui(vec2(NAME, ROW), |ui| {
            ui.set_width(NAME);
            network::mark(ui, bar.network, bar.color);
            let name = format!("{} · {}", bar.name, network::name(bar.network));
            ui.add(Label::new(name).truncate());
        });
        let track = (ui.available_width() - VALUE).max(24.0);
        let (rect, _) = ui.allocate_exact_size(vec2(track, BAR), Sense::hover());
        fill(ui, rect, bar.color, share(bar.value, top));
        let value = words::tick(measure, bar.value);
        ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
            ui.label(RichText::new(value).strong());
        });
    });
}

/// La part de `value` dans `top`, entre 0 et 1.
fn share(value: f64, top: f64) -> f32 {
    if top <= 0.0 {
        return 0.0;
    }
    #[allow(clippy::cast_possible_truncation)] // un rapport entre 0 et 1
    let share = (value / top).clamp(0.0, 1.0) as f32;
    share
}

/// Le fond de la barre, puis sa part remplie.
fn fill(ui: &Ui, rect: Rect, color: Color32, share: f32) {
    let painter = ui.painter();
    painter.rect_filled(rect, CornerRadius::same(4), style::IDLE);
    if share > 0.0 {
        let width = (rect.width() * share).max(BAR);
        let filled = Rect::from_min_size(rect.min, vec2(width, rect.height()));
        painter.rect_filled(filled, CornerRadius::same(4), color);
    }
}
