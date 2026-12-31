//! Ce qui marque un instant plutôt qu'un intervalle : les marqueurs, dans
//! leur bande sous la règle, et la tête de lecture, de haut en bas.
//!
//! Un marqueur porte son libellé et la teinte de sa catégorie ; sa note
//! n'est pas lue. La tête de lecture ne porte rien : c'est un nœud de
//! l'arbre sans libellé, que sa nature, un indicateur de progression,
//! distingue des fondus.

use egui::{Align2, Color32, Rangef, Rect, Shape, Stroke, Ui, WidgetType, pos2};
use svarog_timeline::{MarkerColor, Timecode};

use super::timeline::{Canvas, MARKS, PAD, RULER, font, labeled, unlabeled};
use crate::domain::Scene;

const PLAYHEAD: Color32 = Color32::from_rgb(230, 70, 60);
/// La demi-largeur de la tête de lecture dans la règle, que les libellés
/// de la règle laissent libre.
pub(super) const HEAD: f32 = PAD + 1.0;

/// Les marqueurs visibles : un fanion de leur teinte et leur libellé dans
/// la bande des marqueurs, un trait sur les pistes.
pub(super) fn show_markers(ui: &Ui, canvas: &Canvas, scene: &Scene) {
    let Some(visible) = canvas.visible else {
        return;
    };
    let top = canvas.whole.top() + RULER;
    let band = Rangef::new(top, top + MARKS);
    let painter = ui.painter_at(canvas.area);
    for pin in scene.markers(visible) {
        let x = canvas.x(pin.at);
        let tint = tint(pin.color);
        painter.vline(x, band.max..=canvas.whole.bottom(), (1.0, tint));
        let flag = vec![
            pos2(x, band.min),
            pos2(x + PAD, band.center()),
            pos2(x, band.max),
        ];
        painter.add(Shape::convex_polygon(flag, tint, Stroke::NONE));
        let said = painter.text(
            pos2(x + 2.0 * PAD, band.center()),
            Align2::LEFT_CENTER,
            &pin.label,
            font(),
            tint,
        );
        let rect = Rect::from_x_y_ranges(x..=said.right(), band);
        labeled(ui, ui.id().with(("marker", &pin.id)), rect, &pin.label);
    }
}

/// La tête de lecture : un trait de haut en bas, et sa tête dans la règle.
pub(super) fn show_playhead(ui: &Ui, canvas: &Canvas, at: Timecode) {
    let x = canvas.x(at);
    let whole = canvas.whole;
    let painter = ui.painter_at(canvas.area);
    // Une ombre sous le trait : il se lit sur une image claire de la bande
    // comme sur le fond sombre.
    painter.vline(x, whole.y_range(), (3.0, Color32::from_black_alpha(120)));
    painter.vline(x, whole.y_range(), (1.5, PLAYHEAD));
    let (top, tip) = (whole.top() + 2.0, whole.top() + RULER - 4.0);
    let head = vec![
        pos2(x - HEAD, top),
        pos2(x + HEAD, top),
        pos2(x + HEAD, tip - PAD),
        pos2(x, tip),
        pos2(x - HEAD, tip - PAD),
    ];
    painter.add(Shape::convex_polygon(head, PLAYHEAD, Stroke::NONE));
    let rect = Rect::from_x_y_ranges(x - 1.0..=x + 1.0, whole.y_range());
    unlabeled(
        ui,
        ui.id().with("playhead"),
        rect,
        WidgetType::ProgressIndicator,
    );
}

/// La teinte d'un marqueur, selon sa catégorie.
const fn tint(color: MarkerColor) -> Color32 {
    match color {
        MarkerColor::Red => Color32::from_rgb(225, 75, 65),
        MarkerColor::Orange => Color32::from_rgb(235, 145, 45),
        MarkerColor::Yellow => Color32::from_rgb(225, 205, 65),
        MarkerColor::Green => Color32::from_rgb(85, 185, 95),
        MarkerColor::Cyan => Color32::from_rgb(75, 195, 205),
        MarkerColor::Blue => Color32::from_rgb(75, 125, 225),
        MarkerColor::Purple => Color32::from_rgb(155, 95, 205),
        MarkerColor::White => Color32::from_rgb(230, 230, 230),
    }
}
