//! Les meilleurs posts de la période (SV-425) : les cinq plus vus, leur
//! date, leur réseau et leur compte, leurs chiffres, et une barre de leurs
//! vues rapportées à celles du premier.

use egui::{CornerRadius, Grid, Rect, RichText, Sense, Ui, vec2};

use super::{charts, figures, words};
use crate::buffer::{Period, Post, Survey, best, day_of};
use crate::tabs::network;
use crate::window::style;

/// Les posts montrés.
const COUNT: usize = 5;
/// La longueur de la barre du premier post, et sa hauteur.
const LENGTH: f32 = 160.0;
const HEIGHT: f32 = 10.0;
/// Les titres des colonnes.
const HEADS: [&str; 9] = [
    "",
    "Date",
    "Réseau",
    "Compte",
    "Vues",
    "",
    "Réactions",
    "Commentaires",
    "Partages",
];

/// La carte des meilleurs posts de `period`.
pub(super) fn show(ui: &mut Ui, survey: &Survey, period: Period) {
    let posts = best(survey, period, COUNT);
    let top = posts.first().map_or(0.0, |post| post.harvest.views);
    style::card().show(ui, |ui| {
        ui.set_min_width(ui.available_width());
        style::heading(ui, "Meilleurs posts");
        Grid::new("meilleurs-posts")
            .num_columns(HEADS.len())
            .spacing([24.0, 10.0])
            .show(ui, |ui| {
                for head in HEADS {
                    ui.label(RichText::new(head).size(style::DETAIL).color(style::MUTED));
                }
                ui.end_row();
                for (rank, post) in posts.iter().enumerate() {
                    row(ui, survey, (rank, post), top);
                }
            });
    });
}

/// La ligne du post de rang `rank`.
fn row(ui: &mut Ui, survey: &Survey, (rank, post): (usize, &Post), top: f64) {
    let index = survey.accounts.iter().position(|a| a.id == post.account);
    let account = index.and_then(|index| survey.accounts.get(index));
    ui.label(RichText::new(format!("{}", rank + 1)).color(style::MUTED));
    ui.label(words::day(&day_of(post.at)));
    match account {
        Some(account) => network::badge(ui, &account.network),
        None => {
            ui.label("—");
        }
    }
    ui.label(account.map_or(post.account.as_str(), |account| &account.name));
    let harvest = &post.harvest;
    ui.label(RichText::new(figures::count(harvest.views)).strong());
    let color = index.map_or(style::MUTED, |index| charts::hue(&survey.accounts, index));
    bar(ui, color, harvest.views, top);
    ui.label(figures::count(harvest.reactions));
    ui.label(figures::count(harvest.comments));
    ui.label(figures::count(harvest.shares));
    ui.end_row();
}

/// La barre des vues d'un post, rapportées à `top`.
fn bar(ui: &mut Ui, color: egui::Color32, views: f64, top: f64) {
    let (rect, _) = ui.allocate_exact_size(vec2(LENGTH, HEIGHT), Sense::hover());
    let painter = ui.painter();
    painter.rect_filled(rect, CornerRadius::same(4), style::IDLE);
    if top > 0.0 {
        #[allow(clippy::cast_possible_truncation)] // un rapport entre 0 et 1
        let share = (views / top).clamp(0.0, 1.0) as f32;
        let width = (LENGTH * share).max(HEIGHT);
        let filled = Rect::from_min_size(rect.min, vec2(width, HEIGHT));
        painter.rect_filled(filled, CornerRadius::same(4), color);
    }
}
