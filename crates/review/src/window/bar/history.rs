//! Annuler et Rétablir dans la barre du projet (SV-410) : deux icônes
//! côte à côte, une flèche courbe vers l'arrière puis vers l'avant, comme
//! dans Premiere, Resolve ou `CapCut`, plutôt que deux boutons écrits. Le
//! nœud porte le libellé, que le survol montre avec le raccourci et
//! l'opération que l'historique défait ou refait.

use egui::{Color32, Pos2, Rect, Sense, Shape, Stroke, Ui, WidgetInfo, WidgetType, pos2, vec2};

/// Le côté d'une icône.
const SIDE: f32 = 26.0;
const BRIGHT: Color32 = Color32::from_gray(225);
const QUIET: Color32 = Color32::from_gray(80);

/// Le bouton `label`, une flèche vers l'arrière si `back`, actif si
/// `enabled`, `hint` ce que le survol dit ; vrai s'il vient d'être cliqué.
pub(super) fn arrow(ui: &mut Ui, (label, hint): (&str, String), back: bool, enabled: bool) -> bool {
    let sense = if enabled {
        Sense::click()
    } else {
        Sense::hover()
    };
    let (rect, response) = ui.allocate_exact_size(vec2(SIDE, SIDE), sense);
    response.widget_info(|| WidgetInfo::labeled(WidgetType::Button, enabled, label));
    if enabled && response.hovered() {
        let fill = ui.visuals().widgets.hovered.weak_bg_fill;
        ui.painter().rect_filled(rect, 5.0, fill);
    }
    let ink = if enabled { BRIGHT } else { QUIET };
    curve(ui, rect, back, ink);
    response.on_hover_text(hint).clicked()
}

/// La flèche courbe dans `rect`, sa pointe à gauche si `back`.
fn curve(ui: &Ui, rect: Rect, back: bool, ink: Color32) {
    let side = if back { -1.0 } else { 1.0 };
    let center = rect.center() + vec2(0.0, 2.0);
    let radius = 6.0;
    // Un demi-cercle par le haut, de la pointe vers l'autre bout.
    let points: Vec<Pos2> = (0u8..=10)
        .map(|step| {
            let angle = std::f32::consts::PI * f32::from(step) / 10.0;
            pos2(
                center.x + side * radius * angle.cos(),
                center.y - radius * angle.sin(),
            )
        })
        .collect();
    let (Some(&tip), Some(&tail)) = (points.first(), points.last()) else {
        return;
    };
    let stroke = Stroke::new(1.8, ink);
    ui.painter().add(Shape::line(points, stroke));
    ui.painter()
        .line_segment([tail, tail + vec2(0.0, 4.0)], stroke);
    let tip = tip + vec2(0.0, 1.0);
    let head = vec![
        tip + vec2(-3.5, -1.0),
        tip + vec2(3.5, -1.0),
        tip + vec2(0.0, 4.0),
    ];
    ui.painter()
        .add(Shape::convex_polygon(head, ink, Stroke::NONE));
}
