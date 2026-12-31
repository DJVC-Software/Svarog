//! Ce qui dit la nature d'une piste dans la colonne des noms (SV-395) : un
//! liseré de sa teinte au bord gauche, et une icône tracée devant son nom
//! — une caméra pour l'image, des barres de son, un T pour le texte, une
//! bulle pour les sous-titres. Comme les commandes de la colonne
//! (`rack/glyph.rs`), l'icône est dessinée au pinceau : la police du poste
//! ne garantit aucun symbole.

use egui::{Align2, Color32, CornerRadius, FontId, Painter, Pos2, Rect, Shape, Stroke, pos2, vec2};
use svarog_timeline::TrackKind;

use super::tile::fill;

/// La largeur du liseré.
const BAND: f32 = 3.0;
/// La place de l'icône devant le nom.
pub(super) const WIDTH: f32 = 20.0;

/// Le fond de la colonne des noms sur `column`, le liseré de la nature
/// `kind`, et son icône dans `icon`.
pub(super) fn show(painter: &Painter, column: Rect, icon: Rect, kind: TrackKind) {
    painter.rect_filled(column, CornerRadius::ZERO, Color32::from_gray(24));
    let band = Rect::from_min_size(column.min, vec2(BAND, column.height()));
    painter.rect_filled(band, CornerRadius::ZERO, fill(kind));
    let ink = light(fill(kind));
    let center = icon.center() + vec2(BAND, 0.0);
    match kind {
        TrackKind::Video => camera(painter, center, ink),
        TrackKind::Audio => bars(painter, center, ink),
        TrackKind::Text => letter(painter, center, ink),
        TrackKind::Subtitle => bubble(painter, center, ink),
    }
}

/// La teinte d'une nature, éclaircie pour se lire sur le fond sombre.
fn light(color: Color32) -> Color32 {
    let lift = |channel: u8| channel.saturating_add(90);
    Color32::from_rgb(lift(color.r()), lift(color.g()), lift(color.b()))
}

/// Un boîtier et son objectif.
fn camera(painter: &Painter, center: Pos2, ink: Color32) {
    let body = Rect::from_center_size(center - vec2(2.0, 0.0), vec2(9.0, 8.0));
    painter.rect_filled(body, CornerRadius::same(2), ink);
    let lens = vec![
        pos2(body.right() + 1.0, center.y),
        pos2(body.right() + 5.0, center.y - 4.0),
        pos2(body.right() + 5.0, center.y + 4.0),
    ];
    painter.add(Shape::convex_polygon(lens, ink, Stroke::NONE));
}

/// Quatre barres de son, de hauteurs différentes.
fn bars(painter: &Painter, center: Pos2, ink: Color32) {
    for (nth, height) in [4.0, 10.0, 7.0, 12.0].into_iter().enumerate() {
        #[expect(clippy::cast_precision_loss, reason = "un rang de quatre")]
        let x = center.x - 5.5 + 3.5 * nth as f32;
        painter.vline(
            x,
            center.y - height / 2.0..=center.y + height / 2.0,
            Stroke::new(2.0, ink),
        );
    }
}

/// Un T.
fn letter(painter: &Painter, center: Pos2, ink: Color32) {
    let font = FontId::proportional(14.0);
    painter.text(center, Align2::CENTER_CENTER, "T", font, ink);
}

/// Une bulle à deux lignes.
fn bubble(painter: &Painter, center: Pos2, ink: Color32) {
    let frame = Rect::from_center_size(center, vec2(13.0, 10.0));
    painter.rect_stroke(
        frame,
        CornerRadius::same(2),
        Stroke::new(1.5, ink),
        egui::StrokeKind::Inside,
    );
    for y in [center.y - 1.5, center.y + 1.5] {
        painter.hline(
            frame.left() + 3.0..=frame.right() - 3.0,
            y,
            Stroke::new(1.0, ink),
        );
    }
}
