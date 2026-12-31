//! La répartition de l'engagement (SV-425) : de quoi sont faites les
//! réactions de la période, réactions, commentaires, partages et
//! enregistrements, en une barre empilée et sa légende chiffrée.

use egui::{CornerRadius, Grid, Rect, RichText, Sense, Ui, vec2};

use super::{charts, figures};
use crate::buffer::Harvest;
use crate::look::ENGAGEMENT;
use crate::window::style;

/// La hauteur de la barre.
const HEIGHT: f32 = 18.0;
/// L'écart entre deux parts, au fond de la carte.
const GAP: f32 = 2.0;

/// La carte de la répartition de `total`.
pub(super) fn show(ui: &mut Ui, total: &Harvest) {
    let parts = [
        ("Réactions", total.reactions),
        ("Commentaires", total.comments),
        ("Partages", total.shares),
        ("Enregistrements", total.saves),
    ];
    let all: f64 = parts.iter().map(|(_, value)| value).sum();
    style::card().show(ui, |ui| {
        ui.set_min_width(ui.available_width());
        style::heading(ui, "Répartition de l'engagement");
        ui.label(
            RichText::new(figures::percent(total.engagement()))
                .size(24.0)
                .color(style::BRIGHT),
        );
        ui.add_space(8.0);
        stacked(ui, &parts, all);
        ui.add_space(12.0);
        Grid::new("engagement-parts")
            .num_columns(3)
            .spacing([24.0, 6.0])
            .show(ui, |ui| {
                for ((name, value), color) in parts.iter().zip(ENGAGEMENT) {
                    charts::keyed(ui, color, name);
                    ui.label(RichText::new(figures::count(*value)).strong());
                    let part = if all > 0.0 { value / all * 100.0 } else { 0.0 };
                    ui.label(RichText::new(figures::percent(part)).color(style::MUTED));
                    ui.end_row();
                }
            });
    });
}

/// La barre empilée : une part par compteur, séparées d'un écart du fond.
fn stacked(ui: &mut Ui, parts: &[(&str, f64)], all: f64) {
    let size = vec2(ui.available_width(), HEIGHT);
    let (rect, _) = ui.allocate_exact_size(size, Sense::hover());
    let painter = ui.painter();
    painter.rect_filled(rect, CornerRadius::same(4), style::IDLE);
    if all <= 0.0 {
        return;
    }
    let mut left = rect.left();
    for ((_, value), color) in parts.iter().zip(ENGAGEMENT) {
        #[allow(clippy::cast_possible_truncation)] // un rapport entre 0 et 1
        let width = (value / all) as f32 * rect.width();
        if width >= 1.0 {
            let part = Rect::from_min_size(
                egui::pos2(left, rect.top()),
                vec2((width - GAP).max(1.0), HEIGHT),
            );
            painter.rect_filled(part, CornerRadius::same(4), color);
        }
        left += width;
    }
}
