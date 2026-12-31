//! Une carte par compte dans la Vue d'ensemble (SV-409) : son réseau et son
//! nom, son organisation, puis ses posts, ses vues par post et son
//! engagement sur la période, et sa tendance. Trois cartes par rangée ; un
//! compte sans post ou déconnecté en retrait.

use egui::{Color32, Grid, RichText, Ui};

use super::figures;
use super::view::trend_color;
use crate::buffer::{Board, Line};
use crate::tabs::network;
use crate::window::style;

/// Les cartes d'une rangée.
const ROW: usize = 3;

/// Les cartes, rangée par rangée.
pub(super) fn show(ui: &mut Ui, board: &Board) {
    style::heading(ui, "Par compte");
    for (rank, lines) in board.lines.chunks(ROW).enumerate() {
        if rank > 0 {
            ui.add_space(8.0);
        }
        ui.columns(ROW, |columns| {
            for (column, line) in columns.iter_mut().zip(lines) {
                card(column, line);
            }
        });
    }
}

/// La carte d'un compte.
fn card(ui: &mut Ui, line: &Line) {
    let account = &line.account;
    let quiet = line.rank() > 0;
    let ink = if quiet {
        style::MUTED
    } else {
        Color32::from_gray(235)
    };
    style::card().show(ui, |ui| {
        ui.set_min_width(ui.available_width());
        ui.horizontal(|ui| {
            ui.label(RichText::new(&account.name).size(15.0).strong().color(ink));
            if account.disconnected {
                ui.label(RichText::new("déconnecté").color(style::TOLD));
            }
        });
        ui.horizontal(|ui| {
            network::badge(ui, &account.network);
            ui.label(RichText::new(&account.pack).color(style::MUTED));
        });
        ui.add_space(10.0);
        figures_of(ui, line, ink);
    });
}

/// Les chiffres d'un compte, un libellé en retrait sur chaque valeur.
fn figures_of(ui: &mut Ui, line: &Line, ink: Color32) {
    let harvest = &line.harvest;
    let cells = [
        ("Posts", figures::count(f64::from(harvest.posts)), ink),
        (
            "Vues par post",
            figures::count(harvest.views_per_post()),
            ink,
        ),
        ("Engagement", figures::percent(harvest.engagement()), ink),
        (
            "Tendance",
            figures::trend(line.trend),
            trend_color(line.trend, ink),
        ),
    ];
    Grid::new(("compte-chiffres", &line.account.id))
        .num_columns(cells.len())
        .spacing([18.0, 2.0])
        .show(ui, |ui| {
            for (name, _, _) in &cells {
                ui.label(RichText::new(*name).size(11.0).color(style::MUTED));
            }
            ui.end_row();
            for (_, value, color) in &cells {
                ui.label(RichText::new(value).size(17.0).strong().color(*color));
            }
            ui.end_row();
        });
}
