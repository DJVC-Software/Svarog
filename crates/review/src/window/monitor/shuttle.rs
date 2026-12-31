//! La boucle et la vitesse, entre la durée et les boutons du transport
//! (SV-481) :
//! le bouton Boucle, allumé quand elle est mise, comme Ctrl+L ; puis la
//! vitesse de la lecture qui défile, à l'accent, pour qu'un ×8 ou une
//! lecture arrière ne passent pas pour la lecture ordinaire.
//!
//! **Une icône tracée** : deux flèches en rond, la police du système ne
//! garantissant pas le glyphe d'une boucle.

use egui::{
    Align2, Color32, FontId, Painter, Pos2, Rect, Sense, Shape, Stroke, Ui, WidgetInfo, WidgetType,
    pos2, vec2,
};

use super::super::timeline::labeled;
use super::transport::{BRIGHT, QUIET, STEP};
use crate::domain::Shuttle;
use crate::look::ACCENT;

/// Le libellé du bouton de la boucle.
pub(in crate::window) const LOOP: &str = "Boucle";

/// Le bouton Boucle, son bord gauche en `left`, allumé si `looping`, et
/// la vitesse de `shuttle` après lui ; vrai s'il vient d'être cliqué, et
/// le bord droit de ce qui est dessiné.
pub(super) fn show(
    ui: &Ui,
    left: Pos2,
    (looping, shuttle): (bool, Option<Shuttle>),
) -> (bool, f32) {
    let place = Rect::from_min_size(left - vec2(0.0, STEP / 2.0), vec2(STEP, STEP));
    let response = ui.interact(place, ui.id().with(LOOP), Sense::click());
    response.widget_info(|| WidgetInfo::selected(WidgetType::Checkbox, true, looping, LOOP));
    if response.hovered() {
        let fill = ui.visuals().widgets.hovered.weak_bg_fill;
        ui.painter().rect_filled(place, 6.0, fill);
    }
    let ink = match (looping, response.hovered()) {
        (true, _) => ACCENT,
        (false, true) => BRIGHT,
        (false, false) => QUIET,
    };
    icon(ui.painter(), place.center(), ink);
    let right = shuttle.map_or(place.right(), |shuttle| {
        speed(ui, pos2(place.right() + 8.0, place.center().y), shuttle)
    });
    let clicked = response
        .on_hover_text(format!("{LOOP} entre l'entrée et la sortie (Ctrl+L)"))
        .clicked();
    (clicked, right)
}

/// La vitesse de `shuttle`, son bord gauche en `at` ; rend son bord
/// droit.
fn speed(ui: &Ui, at: Pos2, shuttle: Shuttle) -> f32 {
    let said = shuttle.label();
    let drawn = ui.painter().text(
        at,
        Align2::LEFT_CENTER,
        &said,
        FontId::proportional(15.0),
        ACCENT,
    );
    labeled(
        ui,
        ui.id().with("vitesse"),
        drawn,
        &format!("Vitesse {said}"),
    );
    drawn.right()
}

/// Deux arcs qui se suivent, chacun fini par sa pointe.
fn icon(painter: &Painter, at: Pos2, ink: Color32) {
    let radius = 7.0_f32;
    let stroke = Stroke::new(2.0, ink);
    for half in [0.0_f32, std::f32::consts::PI] {
        let points: Vec<Pos2> = (0..=10)
            .map(|rank| {
                #[expect(clippy::cast_precision_loss, reason = "onze points d'un arc")]
                let angle = half + 0.35 + (rank as f32) * 0.24;
                at + radius * vec2(angle.cos(), angle.sin())
            })
            .collect();
        let tip = points[points.len() - 1];
        let toward = (tip - points[points.len() - 2]).normalized();
        let side = vec2(-toward.y, toward.x);
        let head = vec![tip + toward * 3.5, tip + side * 3.5, tip - side * 3.5];
        painter.add(Shape::line(points, stroke));
        painter.add(Shape::convex_polygon(head, ink, Stroke::NONE));
    }
}
