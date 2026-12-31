//! La grille des meilleurs créneaux (SV-437) : jour × tranche horaire,
//! par réseau, chaque case teintée par la performance relative médiane de
//! ses posts et portant leur nombre. Une case sans post reste vide ; le
//! survol dit sa valeur.

use egui::{Align2, Color32, CornerRadius, FontId, Rect, Sense, Ui, WidgetInfo, WidgetType, vec2};

use super::super::view::{BAD, GOOD};
use super::named::times;
use crate::insight::engine::clock::{BANDS, DAYS};
use crate::insight::engine::{Cell, Grid, PROOF};
use crate::tabs::network;
use crate::window::style;

/// La place des jours à gauche, et des tranches au-dessus.
const LEFT: f32 = 84.0;
const TOP: f32 = 22.0;
/// La hauteur d'une case.
const ROW: f32 = 30.0;

/// Le choix du réseau, puis sa grille.
pub(super) fn show(ui: &mut Ui, grids: &[Grid], chosen: &mut Option<String>) {
    style::card().show(ui, |ui| {
        ui.set_min_width(ui.available_width());
        style::heading(ui, "Meilleurs créneaux");
        ui.horizontal(|ui| {
            for grid in grids {
                let name = grid
                    .network
                    .as_deref()
                    .map_or("Tous les réseaux", network::name);
                if let Some(service) = grid.network.as_deref() {
                    network::mark(ui, service, network::tint(service));
                }
                if ui.selectable_label(*chosen == grid.network, name).clicked() {
                    chosen.clone_from(&grid.network);
                }
            }
        });
        ui.add_space(8.0);
        let grid = grids
            .iter()
            .find(|grid| grid.network == *chosen)
            .or_else(|| grids.first());
        if let Some(grid) = grid {
            paint(ui, grid);
        }
        ui.add_space(6.0);
        let said = format!(
            "Performance relative médiane par case, heure de Paris ; le chiffre est le nombre de \
             posts. Une case de moins de {PROOF} posts est en retrait : elle ne prouve rien seule."
        );
        ui.label(
            egui::RichText::new(said)
                .size(style::DETAIL)
                .color(style::MUTED),
        );
    });
}

/// La grille au pinceau ; le survol d'une case dit sa valeur.
fn paint(ui: &mut Ui, grid: &Grid) {
    let width = ui.available_width();
    let size = vec2(width, TOP + ROW * 7.0);
    let (rect, response) = ui.allocate_exact_size(size, Sense::hover());
    response.widget_info(|| WidgetInfo::labeled(WidgetType::Other, true, "Grille des créneaux"));
    let painter = ui.painter_at(rect);
    let cell = (width - LEFT) / 8.0;
    let small = FontId::proportional(11.0);
    heads(&painter, rect, cell);
    let mut said = None;
    for (day, row) in grid.cells.iter().enumerate() {
        let y = rect.top() + TOP + ROW * index(day);
        let at = egui::pos2(rect.left(), y + ROW / 2.0);
        painter.text(
            at,
            Align2::LEFT_CENTER,
            DAYS[day],
            small.clone(),
            style::MUTED,
        );
        for (band, found) in row.iter().enumerate() {
            let left = rect.left() + LEFT + cell * index(band);
            let min = egui::pos2(left + 2.0, y + 2.0);
            let place = Rect::from_min_size(min, vec2(cell - 4.0, ROW - 4.0));
            square(&painter, place, *found);
            let over = response.hover_pos().is_some_and(|pos| place.contains(pos));
            if over && found.posts > 0 {
                let value = found.relative.map_or_else(|| "—".to_owned(), times);
                said = Some(format!(
                    "{} {} · {value} · {} posts",
                    DAYS[day], BANDS[band], found.posts
                ));
            }
        }
    }
    if let Some(said) = said {
        response.on_hover_text_at_pointer(said);
    }
}

/// Les tranches horaires, au-dessus des colonnes.
fn heads(painter: &egui::Painter, rect: Rect, cell: f32) {
    for (band, name) in BANDS.iter().enumerate() {
        let x = rect.left() + LEFT + cell * (index(band) + 0.5);
        let at = egui::pos2(x, rect.top() + 8.0);
        let font = FontId::proportional(11.0);
        painter.text(at, Align2::CENTER_CENTER, name, font, style::MUTED);
    }
}

/// Une case : sa teinte et son nombre de posts.
fn square(painter: &egui::Painter, place: Rect, found: Cell) {
    painter.rect_filled(
        place,
        CornerRadius::same(4),
        tint(found.relative, found.posts),
    );
    if found.posts > 0 {
        let ink = if found.posts >= PROOF {
            style::BRIGHT
        } else {
            style::MUTED
        };
        let font = FontId::proportional(11.0);
        painter.text(
            place.center(),
            Align2::CENTER_CENTER,
            found.posts.to_string(),
            font,
            ink,
        );
    }
}

#[allow(clippy::cast_precision_loss)] // sept jours, huit tranches
const fn index(place: usize) -> f32 {
    place as f32
}

/// La teinte d'une case : vers l'accent au-dessus de ×1, vers le rouge
/// en dessous, gris 46 sans post ; plus pâle tant qu'elle ne prouve rien.
fn tint(relative: Option<f64>, posts: usize) -> Color32 {
    let bed = Color32::from_gray(46);
    let Some(relative) = relative.filter(|_| posts > 0) else {
        return bed;
    };
    #[allow(clippy::cast_possible_truncation)] // un rapport entre 0 et 1
    let strength = (relative.max(1e-3).ln().abs() / 2_f64.ln()).min(1.0) as f32;
    let strength = if posts >= PROOF {
        strength
    } else {
        strength * 0.4
    };
    let toward = if relative >= 1.0 { GOOD } else { BAD };
    lerp(bed, toward, 0.15 + 0.75 * strength)
}

fn lerp(from: Color32, to: Color32, at: f32) -> Color32 {
    #[allow(clippy::cast_possible_truncation, clippy::cast_sign_loss)] // entre 0 et 255
    let mix = |a: u8, b: u8| (f32::from(a) + (f32::from(b) - f32::from(a)) * at).round() as u8;
    Color32::from_rgb(
        mix(from.r(), to.r()),
        mix(from.g(), to.g()),
        mix(from.b(), to.b()),
    )
}
