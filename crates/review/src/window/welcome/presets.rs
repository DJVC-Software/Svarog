//! Les préréglages d'un projet neuf (SV-415) : une carte par cadre, la
//! forme du cadre dessinée à son rapport, le nom de l'écran où il se
//! publie, son rapport et sa taille. Quatre de front sur une fenêtre
//! large, deux par ligne sur une étroite.

use egui::{
    Align2, CornerRadius, FontId, Rect, Sense, Stroke, StrokeKind, Ui, WidgetInfo, WidgetType,
    pos2, vec2,
};

use crate::domain::Format;
use crate::look::{ACCENT, ACCENT_DEEP};
use crate::window::style::{BRIGHT, DETAIL, HOVER, HOVER_EDGE, IDLE, IDLE_EDGE, MUTED};

/// La hauteur d'une carte.
const TALL: f32 = 120.0;
/// Le côté de la boîte où la forme du cadre se dessine.
const SHAPE: f32 = 48.0;
/// L'écart entre deux cartes.
const GAP: f32 = 8.0;

/// L'écran où un cadre se publie, tel que la carte le nomme.
const fn screen(format: Format) -> &'static str {
    match format {
        Format::Landscape => "YouTube",
        Format::Portrait => "TikTok · Reels · Shorts",
        Format::Square => "Carré",
        Format::Feed => "Instagram",
    }
}

/// Le nom entier d'un préréglage : « `YouTube` · 16:9 · 1920 × 1080 ».
pub(super) fn named(format: Format) -> String {
    format!("{} · {}", screen(format), sized(format))
}

/// Le rapport puis la taille : « 16:9 · 1920 × 1080 ».
fn sized(format: Format) -> String {
    let (width, height) = format.size();
    format!("{} · {width} × {height}", format.ratio())
}

/// Les cartes ; `chosen` devient le cadre de celle qu'un clic choisit.
pub(super) fn cards(ui: &mut Ui, chosen: &mut Format) {
    let across: u8 = if ui.available_width() < 560.0 { 2 } else { 4 };
    let width = (ui.available_width() - GAP * f32::from(across - 1)) / f32::from(across);
    for row in Format::ALL.chunks(usize::from(across)) {
        ui.horizontal(|ui| {
            ui.spacing_mut().item_spacing.x = GAP;
            for format in row {
                if card(ui, *format, *chosen == *format, width) {
                    *chosen = *format;
                }
            }
        });
        ui.add_space(GAP - ui.spacing().item_spacing.y);
    }
}

/// La carte de `format`, de `width` de large ; vrai si elle vient d'être
/// cliquée.
fn card(ui: &mut Ui, format: Format, selected: bool, width: f32) -> bool {
    let (rect, response) = ui.allocate_exact_size(vec2(width, TALL), Sense::click());
    response.widget_info(|| {
        WidgetInfo::selected(WidgetType::RadioButton, true, selected, named(format))
    });
    let lit = ui
        .ctx()
        .animate_bool_with_time(response.id, response.hovered(), 0.12);
    let painter = ui.painter();
    let (fill, edge) = if selected {
        (ACCENT_DEEP, Stroke::new(2.0, ACCENT))
    } else {
        let edge = IDLE_EDGE.lerp_to_gamma(HOVER_EDGE, lit);
        (IDLE.lerp_to_gamma(HOVER, lit), Stroke::new(1.0, edge))
    };
    painter.rect(rect, CornerRadius::same(6), fill, edge, StrokeKind::Inside);
    let room = Rect::from_center_size(pos2(rect.center().x, rect.top() + 40.0), vec2(SHAPE, SHAPE));
    shape(ui, room, format, selected);
    let at = pos2(rect.center().x, rect.bottom() - 32.0);
    let body = FontId::proportional(12.5);
    painter.text(at, Align2::CENTER_CENTER, screen(format), body, BRIGHT);
    let at = pos2(rect.center().x, rect.bottom() - 16.0);
    let small = FontId::proportional(DETAIL);
    let quiet = if selected {
        BRIGHT.gamma_multiply(0.7)
    } else {
        MUTED
    };
    painter.text(at, Align2::CENTER_CENTER, sized(format), small, quiet);
    response.on_hover_text(named(format)).clicked()
}

/// La forme du cadre de `format`, au plus grand dans `room`, à son
/// rapport, avec la marque d'une image au centre.
fn shape(ui: &Ui, room: Rect, format: Format, selected: bool) {
    let (width, height) = format.size();
    #[expect(
        clippy::cast_precision_loss,
        reason = "des côtés de moins de 2 000 pixels"
    )]
    let ratio = width as f32 / height as f32;
    let size = if ratio >= 1.0 {
        vec2(SHAPE, SHAPE / ratio)
    } else {
        vec2(SHAPE * ratio, SHAPE)
    };
    let frame = Rect::from_center_size(room.center(), size);
    let painter = ui.painter();
    let ink = if selected { ACCENT } else { MUTED };
    painter.rect(
        frame,
        CornerRadius::same(4),
        ink.gamma_multiply(0.16),
        Stroke::new(1.5, ink),
        StrokeKind::Inside,
    );
    let center = frame.center();
    let play = vec![
        center + vec2(-4.0, -6.0),
        center + vec2(7.0, 0.0),
        center + vec2(-4.0, 6.0),
    ];
    painter.add(egui::Shape::convex_polygon(play, ink, Stroke::NONE));
}
