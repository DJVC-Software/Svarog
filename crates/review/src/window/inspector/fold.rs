//! Une section repliable de l'inspecteur (SV-410) : une carte nette, son
//! titre et un chevron en tête, que le clic replie ou déplie, comme les
//! sections de l'inspecteur de Resolve ou les effets de Premiere.
//!
//! **Le repli tient au titre, pas au clip** : la Couleur repliée le reste
//! d'un clip à l'autre, comme on range un panneau, gardé par la mémoire
//! d'egui le temps de la fenêtre.

use egui::{
    Align2, Color32, FontId, Frame, Id, Margin, Pos2, Sense, Shape, Stroke, Ui, WidgetInfo,
    WidgetType, pos2, vec2,
};

/// La hauteur de la tête d'une section.
const HEAD: f32 = 22.0;
const FILL: Color32 = Color32::from_gray(35);
const EDGE: Color32 = Color32::from_gray(50);
const TITLE: Color32 = Color32::from_gray(230);
const CHEVRON: Color32 = Color32::from_gray(150);

/// La section `title`, dépliée à sa première vue ; ce que `body` demande
/// quand elle est dépliée.
pub(super) fn fold<R>(
    ui: &mut Ui,
    title: &str,
    body: impl FnOnce(&mut Ui) -> Option<R>,
) -> Option<R> {
    let id = Id::new(("inspecteur-section", title));
    let open = ui.data(|data| data.get_temp::<bool>(id)).unwrap_or(true);
    let asked = Frame::new()
        .fill(FILL)
        .stroke(Stroke::new(1.0, EDGE))
        .corner_radius(6)
        .inner_margin(Margin::symmetric(10, 8))
        .show(ui, |ui| {
            ui.set_min_width(ui.available_width());
            if head(ui, title, open) {
                ui.data_mut(|data| data.insert_temp(id, !open));
            }
            if !open {
                return None;
            }
            ui.add_space(6.0);
            body(ui)
        })
        .inner;
    ui.add_space(8.0);
    asked
}

/// La tête de la section : le chevron et le titre ; vrai si elle vient
/// d'être cliquée.
fn head(ui: &mut Ui, title: &str, open: bool) -> bool {
    let size = vec2(ui.available_width(), HEAD);
    let (rect, response) = ui.allocate_exact_size(size, Sense::click());
    response.widget_info(|| WidgetInfo::selected(WidgetType::CollapsingHeader, true, open, title));
    let painter = ui.painter();
    chevron(painter, pos2(rect.left() + 6.0, rect.center().y), open);
    let ink = if response.hovered() {
        Color32::WHITE
    } else {
        TITLE
    };
    painter.text(
        pos2(rect.left() + 18.0, rect.center().y),
        Align2::LEFT_CENTER,
        title,
        FontId::proportional(13.0),
        ink,
    );
    response.clicked()
}

/// Un chevron centré en `at`, vers le bas déplié, vers la droite replié.
fn chevron(painter: &egui::Painter, at: Pos2, open: bool) {
    let points = if open {
        vec![
            at + vec2(-4.0, -2.0),
            at + vec2(4.0, -2.0),
            at + vec2(0.0, 3.0),
        ]
    } else {
        vec![
            at + vec2(-2.0, -4.0),
            at + vec2(3.0, 0.0),
            at + vec2(-2.0, 4.0),
        ]
    };
    painter.add(Shape::convex_polygon(points, CHEVRON, Stroke::NONE));
}
