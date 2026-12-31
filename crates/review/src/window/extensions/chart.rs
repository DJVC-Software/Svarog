//! Le graphique d'un panneau d'extension (SV-498), tracé au pinceau
//! d'egui comme ceux de Diffusion (docs/design/README.md § 3) : l'accent,
//! des barres aux coins de 4 sur une piste gris 46, une courbe de 2 points
//! sur une aire légère, la grille en `EDGE`, les graduations en `MUTED`
//! taille 11, et au survol un repère et une bulle « libellé · valeur ».

use egui::{
    Align, Align2, CornerRadius, FontId, Label, Layout, Mesh, Pos2, Rect, RichText, Sense, Shape,
    Stroke, Ui, pos2, vec2,
};

use crate::extension::{Chart, Shape as Form};
use crate::look::ACCENT;
use crate::tabs::analytics::axis::{self, Scale};
use crate::tabs::analytics::figures;
use crate::window::style::{self, MUTED};

/// La hauteur d'une ligne de barre, et celle de la barre.
const ROW: f32 = 24.0;
const BAR: f32 = 12.0;
/// La hauteur d'une courbe, et les marges de son cadre pour les
/// graduations.
const HEIGHT: f32 = 160.0;
const LEFT: f32 = 44.0;
const BOTTOM: f32 = 20.0;

/// Le graphique, son titre au-dessus.
pub(super) fn show(ui: &mut Ui, id: (&str, usize), chart: &Chart) {
    if !chart.title.is_empty() {
        style::heading(ui, &chart.title);
    }
    match chart.shape {
        Form::Bars => bars(ui, chart),
        Form::Line => line(ui, id, chart),
    }
}

/// Une valeur à la française, son unité derrière : « 12 345 vues »,
/// « 4,5 s ».
pub(super) fn figure(value: f64, unit: &str) -> String {
    let tenths = (value.abs() * 10.0).round();
    let whole = figures::count((tenths / 10.0).trunc());
    let sign = if value < 0.0 && tenths > 0.0 {
        "−"
    } else {
        ""
    };
    let rest = tenths % 10.0;
    let number = if rest == 0.0 {
        format!("{sign}{whole}")
    } else {
        format!("{sign}{whole},{rest:.0}")
    };
    if unit.is_empty() {
        number
    } else {
        format!("{number}\u{a0}{unit}")
    }
}

/// Une barre par point, dans l'ordre de l'extension, sa valeur au bout.
fn bars(ui: &mut Ui, chart: &Chart) {
    let top = chart
        .points
        .iter()
        .map(|(_, value)| *value)
        .fold(0.0, f64::max);
    let name = (ui.available_width() * 0.35).clamp(48.0, 160.0);
    for (label, value) in &chart.points {
        let size = vec2(ui.available_width(), ROW);
        ui.allocate_ui_with_layout(size, Layout::left_to_right(Align::Center), |ui| {
            ui.allocate_ui(vec2(name, ROW), |ui| {
                ui.set_width(name);
                ui.add(Label::new(label.as_str()).truncate());
            });
            let said = figure(*value, &chart.unit);
            let room = ui.fonts_mut(|fonts| {
                fonts
                    .layout_no_wrap(said.clone(), FontId::proportional(12.5), MUTED)
                    .size()
                    .x
            });
            let track = (ui.available_width() - room - 12.0).max(24.0);
            let (rect, _) = ui.allocate_exact_size(vec2(track, BAR), Sense::hover());
            fill(ui, rect, share(*value, top));
            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                ui.label(RichText::new(said).strong());
            });
        });
    }
}

/// La part de `value` dans `top`, entre 0 et 1.
fn share(value: f64, top: f64) -> f32 {
    if top <= 0.0 {
        return 0.0;
    }
    #[allow(clippy::cast_possible_truncation)] // un rapport entre 0 et 1
    let share = (value / top).clamp(0.0, 1.0) as f32;
    share
}

/// La piste de la barre, puis sa part remplie.
fn fill(ui: &Ui, rect: Rect, share: f32) {
    let painter = ui.painter();
    painter.rect_filled(rect, CornerRadius::same(4), style::IDLE);
    if share > 0.0 {
        let width = (rect.width() * share).max(BAR);
        let filled = Rect::from_min_size(rect.min, vec2(width, rect.height()));
        painter.rect_filled(filled, CornerRadius::same(4), ACCENT);
    }
}

/// La courbe, sa grille et ses libellés ; le point survolé et sa bulle.
fn line(ui: &mut Ui, id: (&str, usize), chart: &Chart) {
    let size = vec2(ui.available_width(), HEIGHT);
    let (rect, response) = ui.allocate_exact_size(size, Sense::hover());
    let plot = Rect::from_min_max(rect.min + vec2(LEFT, 8.0), rect.max - vec2(12.0, BOTTOM));
    let top = chart
        .points
        .iter()
        .map(|(_, value)| *value)
        .fold(0.0, f64::max);
    let scale = axis::scale(top);
    let painter = ui.painter_at(rect);
    grid(&painter, plot, scale);
    labels(&painter, plot, chart);
    let count = chart.points.len();
    let points: Vec<Pos2> = chart
        .points
        .iter()
        .enumerate()
        .map(|(index, (_, value))| pos2(axis::x(plot, index, count), axis::y(plot, scale, *value)))
        .collect();
    area(&painter, plot, &points);
    painter.add(Shape::line(points.clone(), Stroke::new(2.0, ACCENT)));
    if let Some(hovered) = response.hover_pos() {
        guide(ui, (&painter, plot), (id, hovered), (chart, &points));
    }
}

/// Le repère du point le plus proche de `hovered`, et sa bulle « libellé
/// · valeur ».
fn guide(
    ui: &Ui,
    (painter, plot): (&egui::Painter, Rect),
    (id, hovered): ((&str, usize), Pos2),
    (chart, points): (&Chart, &[Pos2]),
) {
    let index = nearest(points, hovered.x);
    let (Some(at), Some((label, value))) = (points.get(index), chart.points.get(index)) else {
        return;
    };
    let edge = Stroke::new(1.0, style::HOVER_EDGE);
    painter.vline(at.x, plot.top()..=plot.bottom(), edge);
    painter.circle(*at, 4.5, ACCENT, Stroke::new(2.0, style::BAR));
    let said = format!("{label} · {}", figure(*value, &chart.unit));
    egui::Area::new(egui::Id::new(("bloc-courbe-bulle", id)))
        .order(egui::Order::Tooltip)
        .fixed_pos(hovered + egui::Vec2::splat(16.0))
        .constrain(true)
        .interactable(false)
        .show(ui.ctx(), |ui| {
            egui::Frame::popup(ui.style()).show(ui, |ui| {
                ui.label(RichText::new(said).strong());
            });
        });
}

/// Les lignes de graduation et leurs valeurs, à gauche du cadre.
fn grid(painter: &egui::Painter, plot: Rect, scale: Scale) {
    let font = FontId::proportional(style::DETAIL);
    let mut value = 0.0;
    while value <= scale.top + scale.step / 2.0 {
        let at = axis::y(plot, scale, value);
        painter.hline(
            plot.left()..=plot.right(),
            at,
            Stroke::new(1.0, style::EDGE),
        );
        let anchor = pos2(plot.left() - 8.0, at);
        painter.text(
            anchor,
            Align2::RIGHT_CENTER,
            figure(value, ""),
            font.clone(),
            MUTED,
        );
        value += scale.step;
    }
}

/// Le premier et le dernier libellé sous le cadre, alignés sur ses bords.
fn labels(painter: &egui::Painter, plot: Rect, chart: &Chart) {
    let font = FontId::proportional(style::DETAIL);
    let below = plot.bottom() + 6.0;
    if let Some((first, _)) = chart.points.first() {
        painter.text(
            pos2(plot.left(), below),
            Align2::LEFT_TOP,
            first,
            font.clone(),
            MUTED,
        );
    }
    if let (Some((last, _)), true) = (chart.points.last(), chart.points.len() > 1) {
        painter.text(
            pos2(plot.right(), below),
            Align2::RIGHT_TOP,
            last,
            font,
            MUTED,
        );
    }
}

/// L'aire sous la courbe, en bandes verticales : la courbe n'est pas
/// convexe.
fn area(painter: &egui::Painter, plot: Rect, points: &[Pos2]) {
    let fill = ACCENT.gamma_multiply(0.18);
    let mut mesh = Mesh::default();
    for point in points {
        mesh.colored_vertex(*point, fill);
        mesh.colored_vertex(pos2(point.x, plot.bottom()), fill.gamma_multiply(0.2));
    }
    for band in 1..u32::try_from(points.len()).unwrap_or(0) {
        let (top, low) = (2 * band, 2 * band + 1);
        mesh.add_triangle(top - 2, low - 2, top);
        mesh.add_triangle(low - 2, low, top);
    }
    painter.add(mesh);
}

/// Le point le plus proche de l'abscisse `x`.
fn nearest(points: &[Pos2], x: f32) -> usize {
    points
        .iter()
        .enumerate()
        .min_by(|(_, a), (_, b)| (a.x - x).abs().total_cmp(&(b.x - x).abs()))
        .map_or(0, |(index, _)| index)
}
