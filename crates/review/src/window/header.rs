//! L'en-tête d'un panneau du montage dans la fenêtre principale (SV-456) :
//! son nom à gauche, et à droite le bouton qui l'ouvre dans sa fenêtre,
//! puis la croix qui le masque (SV-467), sauf pour la timeline.
//! Tiré hors de la fenêtre, l'en-tête y ouvre le panneau, sous le
//! pointeur (`split/tear.rs`), comme les panneaux de Premiere ou de
//! Resolve qu'on décroche.
//!
//! Il n'existe qu'avec les onglets autour, qui gardent la disposition :
//! la fenêtre de montage seule n'a rien où détacher. Dans sa fenêtre, le
//! panneau n'en a pas : la barre de titre du bureau le nomme, et la
//! fermer le rattache.

use egui::{
    Align2, CursorIcon, FontId, Id, Rect, Response, Sense, Stroke, Ui, WidgetInfo, WidgetType, vec2,
};

use super::style;
use crate::split::board::{self, Ask};
use crate::split::{Pane, tear};

/// La hauteur de l'en-tête : une cible de 24 points (guide § 5).
const HEIGHT: f32 = 24.0;
/// Le libellé du bouton qui détache.
const DETACH: &str = "Ouvrir dans une fenêtre";
/// Le libellé de la croix qui masque.
pub(super) const MASK: &str = "Masquer le panneau";

/// L'en-tête de `pane`, en haut de `ui`.
pub(super) fn show(ui: &mut Ui, pane: Pane) {
    let (rect, strip) =
        ui.allocate_exact_size(vec2(ui.available_width(), HEIGHT), Sense::click_and_drag());
    strip.widget_info(|| WidgetInfo::labeled(WidgetType::Label, true, pane.name()));
    let strip = strip.on_hover_cursor(CursorIcon::Grab);
    let painter = ui.painter();
    painter.text(
        rect.left_center() + vec2(4.0, 0.0),
        Align2::LEFT_CENTER,
        pane.name(),
        FontId::proportional(style::DETAIL),
        style::MUTED,
    );
    let corner = Rect::from_center_size(rect.right_center() - vec2(12.0, 0.0), vec2(24.0, 24.0));
    let detach = if pane.maskable() {
        if button(ui, (corner, strip.id.with("masquer")), MASK).clicked() {
            board::ask(ui.ctx(), Ask::Mask(pane));
        }
        corner.translate(vec2(-26.0, 0.0))
    } else {
        corner
    };
    if button(
        ui,
        (detach, strip.id.with("ouvrir dans une fenêtre")),
        DETACH,
    )
    .clicked()
    {
        board::ask(ui.ctx(), Ask::Detach(pane, None));
    }
    let far = |at| tear::outside(ui, at);
    if let Some(torn) = tear::torn(ui, (&strip, pane), far, "Tirer hors de la fenêtre") {
        board::ask(ui.ctx(), Ask::Detach(pane, torn.at));
    }
}

/// Le bouton de l'en-tête libellé `label` sur `rect` : le symbole du
/// détachement, ou une croix pour masquer.
fn button(ui: &Ui, (rect, id): (Rect, Id), label: &str) -> Response {
    let response = ui.interact(rect, id, Sense::click());
    response.widget_info(|| WidgetInfo::labeled(WidgetType::Button, true, label));
    let ink = if response.hovered() {
        style::BRIGHT
    } else {
        style::MUTED
    };
    let painter = ui.painter();
    if response.hovered() {
        painter.rect_filled(rect.shrink(2.0), 4, style::HOVER);
    }
    if label == MASK {
        let arm = 4.5;
        let c = rect.center();
        let stroke = Stroke::new(1.5, ink);
        painter.line_segment([c + vec2(-arm, -arm), c + vec2(arm, arm)], stroke);
        painter.line_segment([c + vec2(-arm, arm), c + vec2(arm, -arm)], stroke);
    } else {
        tear::mark(painter, rect.center(), (ink, style::SIDE));
    }
    response.on_hover_text(label)
}
