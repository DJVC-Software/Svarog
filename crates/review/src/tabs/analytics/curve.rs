//! La courbe dans le temps (SV-425) : une mesure jour par jour, le total
//! sur une aire légère ou une ligne par compte, et au survol le jour et
//! ses valeurs, dans une bulle qui suit le pointeur.

use egui::epaint::{Mesh, PathShape};
use egui::{
    Align2, Area, Color32, FontId, Frame, Id, Order, Painter, Pos2, Rect, RichText, Sense, Shape,
    Stroke, Ui, Vec2, WidgetInfo, WidgetType, pos2, vec2,
};

use super::axis::{self, Scale};
use super::{charts, words};
use crate::buffer::{Day, Measure};
use crate::window::style;

/// La hauteur du cadre, axes compris.
const HEIGHT: f32 = 260.0;
/// La place des valeurs à gauche, et des dates dessous.
const LEFT: f32 = 64.0;
const BOTTOM: f32 = 28.0;
/// L'opacité de l'aire sous le total.
const AREA: f32 = 0.16;
/// Un jour, en secondes.
const DAY: i64 = 86_400;

/// Une série de la courbe.
pub(super) struct Series {
    pub name: String,
    pub color: Color32,
    pub values: Vec<f64>,
}

/// Un repère daté sur la courbe : la rupture de régime d'un compte
/// (SV-461), son libellé court en tête et sa phrase au survol.
pub(super) struct Mark {
    pub at: i64,
    pub label: String,
    pub said: String,
}

/// Ce que la courbe montre.
pub(super) struct Curve<'a> {
    pub days: &'a [Day],
    pub series: Vec<Series>,
    pub measure: Measure,
    /// Vrai pour le total seul : une aire le souligne.
    pub filled: bool,
    pub marks: &'a [Mark],
}

/// La courbe, et sa bulle au survol.
pub(super) fn show(ui: &mut Ui, curve: &Curve<'_>) {
    let size = vec2(ui.available_width(), HEIGHT);
    let (rect, response) = ui.allocate_exact_size(size, Sense::hover());
    let label = format!("Courbe : {} par jour", words::name(curve.measure));
    response.widget_info(|| WidgetInfo::labeled(WidgetType::Other, true, &label));
    let plot = Rect::from_min_max(rect.min + vec2(LEFT, 8.0), rect.max - vec2(12.0, BOTTOM));
    let max = curve
        .series
        .iter()
        .flat_map(|series| series.values.iter().copied())
        .fold(0.0, f64::max);
    let scale = axis::scale(max);
    let painter = ui.painter_at(rect);
    axis::values(&painter, plot, scale, curve.measure);
    axis::dates(&painter, plot, curve.days);
    for series in &curve.series {
        let points = points(plot, scale, &series.values);
        if curve.filled {
            area(&painter, plot, &points, series.color);
        }
        painter.add(PathShape::line(points, Stroke::new(2.0, series.color)));
    }
    let said = marked(&painter, plot, curve);
    if let Some(pointer) = response.hover_pos() {
        let count = curve.days.len();
        let index = nearest(plot, count, pointer.x);
        guide(&painter, (plot, scale), curve, index);
        bubble(ui, pointer, curve, index);
    }
    if !said.is_empty() {
        response.on_hover_text(said.join("\n"));
    }
}

/// Les repères de la période : un trait pointillé à leur jour, leur
/// libellé en tête ; et leurs phrases, pour le survol.
fn marked(painter: &Painter, plot: Rect, curve: &Curve<'_>) -> Vec<String> {
    let count = curve.days.len();
    let mut said = Vec::new();
    for mark in curve.marks {
        let Some(index) = curve.days.iter().rposition(|day| day.start <= mark.at) else {
            continue;
        };
        if index + 1 == count && mark.at >= curve.days[index].start + DAY {
            continue;
        }
        let x = axis::x(plot, index, count);
        let stroke = Stroke::new(1.0, style::MUTED);
        let top = plot.top() + 16.0;
        painter.add(Shape::dashed_line(
            &[pos2(x, top), pos2(x, plot.bottom())],
            stroke,
            4.0,
            3.0,
        ));
        let font = FontId::proportional(style::DETAIL);
        painter.text(
            pos2(x, plot.top()),
            Align2::CENTER_TOP,
            &mark.label,
            font,
            style::MUTED,
        );
        said.push(mark.said.clone());
    }
    said
}

/// Les points d'une série dans `plot`.
fn points(plot: Rect, scale: Scale, values: &[f64]) -> Vec<Pos2> {
    values
        .iter()
        .enumerate()
        .map(|(index, value)| {
            pos2(
                axis::x(plot, index, values.len()),
                axis::y(plot, scale, *value),
            )
        })
        .collect()
}

/// L'aire entre la courbe et l'axe, en bandes verticales : la courbe n'est
/// pas convexe, et un polygone convexe la déborderait.
fn area(painter: &Painter, plot: Rect, points: &[Pos2], color: Color32) {
    let fill = color.gamma_multiply(AREA);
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

/// Le jour le plus proche de l'abscisse `x`.
fn nearest(plot: Rect, count: usize, x: f32) -> usize {
    if count < 2 {
        return 0;
    }
    #[allow(clippy::cast_precision_loss)] // une période tient en 90 jours
    let last = (count - 1) as f32;
    let share = ((x - plot.left()) / plot.width()).clamp(0.0, 1.0);
    #[allow(clippy::cast_possible_truncation, clippy::cast_sign_loss)] // entre 0 et `last`
    let index = (share * last).round() as usize;
    index
}

/// Le trait du jour survolé, et le point de chaque série sur lui.
fn guide(painter: &Painter, (plot, scale): (Rect, Scale), curve: &Curve<'_>, index: usize) {
    let x = axis::x(plot, index, curve.days.len());
    let stroke = Stroke::new(1.0, style::HOVER_EDGE);
    painter.vline(x, plot.top()..=plot.bottom(), stroke);
    for series in &curve.series {
        let value = series.values.get(index).copied().unwrap_or_default();
        let at = pos2(x, axis::y(plot, scale, value));
        painter.circle(at, 4.5, series.color, Stroke::new(2.0, style::BAR));
    }
}

/// La bulle du jour survolé : la date et la valeur du total, ou la date
/// puis la valeur de chaque compte, du plus fort au plus faible.
fn bubble(ui: &Ui, pointer: Pos2, curve: &Curve<'_>, index: usize) {
    let Some(day) = curve.days.get(index) else {
        return;
    };
    let value = |series: &Series| series.values.get(index).copied().unwrap_or_default();
    Area::new(Id::new("courbe-bulle"))
        .order(Order::Tooltip)
        .fixed_pos(pointer + Vec2::splat(16.0))
        .constrain(true)
        .interactable(false)
        .show(ui.ctx(), |ui| {
            Frame::popup(ui.style()).show(ui, |ui| match curve.series.as_slice() {
                [only] if curve.filled => {
                    let amount = words::amount(curve.measure, value(only));
                    ui.label(RichText::new(format!("{} · {amount}", words::day(day))).strong());
                }
                all => {
                    ui.label(RichText::new(words::day(day)).strong());
                    let mut ranked: Vec<&Series> = all.iter().collect();
                    ranked.sort_by(|a, b| value(b).total_cmp(&value(a)));
                    for series in ranked {
                        let amount = words::amount(curve.measure, value(series));
                        charts::keyed(ui, series.color, &format!("{} · {amount}", series.name));
                    }
                }
            });
        });
}
