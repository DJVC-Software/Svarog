//! L'incertitude d'un constat dessinée (SV-457) : une barre centrée sur
//! ×1 en échelle log, un trait épais pour l'intervalle à 80 %, un trait
//! fin pour celui à 95 %, un point pour l'effet ; jamais une barre pleine
//! partie de zéro, qui suggérerait une certitude. Et le mot du constat, en
//! pastille.

use egui::{
    Color32, CornerRadius, Frame, Margin, Rect, RichText, Sense, Stroke, Ui, WidgetInfo,
    WidgetType, pos2, vec2,
};

use super::named::times;
use crate::insight::engine::{Ratio, Word};
use crate::window::style;

/// La barre : largeur, hauteur.
const WIDE: f32 = 140.0;
const HIGH: f32 = 16.0;
/// Les bornes de l'échelle, ×0,25 à ×4 : au-delà, la barre s'arrête au
/// bord et le survol dit la valeur.
const REACH: f64 = 4.0;

/// La barre de `ratio`, teintée `ink`.
pub(super) fn strip(ui: &mut Ui, ratio: &Ratio, ink: Color32) {
    let (rect, response) = ui.allocate_exact_size(vec2(WIDE, HIGH), Sense::hover());
    let said = format!(
        "Effet {} · 8 chances sur 10 entre {} et {} · 95 sur 100 entre {} et {}",
        times(ratio.effect),
        times(ratio.low80),
        times(ratio.high80),
        times(ratio.low),
        times(ratio.high),
    );
    response.widget_info(|| WidgetInfo::labeled(WidgetType::Label, true, &said));
    let painter = ui.painter_at(rect);
    let y = rect.center().y;
    let x = |value: f64| place(rect, value);
    scale(&painter, rect);
    let faded = ink.gamma_multiply(0.55);
    painter.line_segment(
        [pos2(x(ratio.low), y), pos2(x(ratio.high), y)],
        Stroke::new(2.0, faded),
    );
    let band = Rect::from_min_max(
        pos2(x(ratio.low80), y - 3.0),
        pos2(x(ratio.high80), y + 3.0),
    );
    painter.rect_filled(band, CornerRadius::same(3), ink);
    painter.circle_filled(pos2(x(ratio.effect), y), 4.5, style::BRIGHT);
    painter.circle_stroke(pos2(x(ratio.effect), y), 4.5, Stroke::new(1.5, ink));
    response.on_hover_text(said);
}

/// La piste et ses repères : ×1 en clair, ×0,5 et ×2 en retrait.
fn scale(painter: &egui::Painter, rect: Rect) {
    let y = rect.center().y;
    painter.line_segment(
        [pos2(rect.left(), y), pos2(rect.right(), y)],
        Stroke::new(1.0, style::IDLE_EDGE),
    );
    for (mark, tall) in [(0.5, 3.0), (1.0, 7.0), (2.0, 3.0)] {
        let ink = if tall > 4.0 {
            style::MUTED
        } else {
            style::HOVER_EDGE
        };
        let x = place(rect, mark);
        painter.line_segment(
            [pos2(x, y - tall), pos2(x, y + tall)],
            Stroke::new(1.0, ink),
        );
    }
}

/// L'échelle de la barre : ×1 au milieu, ×0,25 et ×4 aux bords.
#[expect(
    clippy::cast_possible_truncation,
    reason = "une abscisse d'écran tient dans un f32"
)]
fn place(rect: Rect, value: f64) -> f32 {
    let reach = REACH.ln();
    let share = f64::midpoint(value.max(1e-6).ln().clamp(-reach, reach) / reach, 1.0);
    rect.left() + rect.width() * share as f32
}

/// Le mot d'un constat, en pastille teintée `ink` : pleine pour
/// « solide », en contour pour « probable » et « piste ».
pub(super) fn badge(ui: &mut Ui, word: Word, ink: Color32) {
    let solid = word == Word::Solid;
    let (fill, text) = if solid {
        (ink, style::ON_ACCENT)
    } else {
        (Color32::TRANSPARENT, ink)
    };
    Frame::new()
        .fill(fill)
        .stroke(Stroke::new(1.0, ink))
        .corner_radius(8)
        .inner_margin(Margin::symmetric(6, 0))
        .show(ui, |ui| {
            ui.label(RichText::new(word.name()).size(style::DETAIL).color(text));
        });
}
