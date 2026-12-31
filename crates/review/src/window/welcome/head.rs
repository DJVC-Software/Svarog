//! La tête de l'accueil (SV-415) : la marque de Svarog, le « S » sur
//! l'accent du rail des onglets (`tabs/rail.rs`), sa phrase, et les deux
//! grandes actions côte à côte.
//!
//! Les icônes sont tracées, comme celles du rail : rien ne dit que la
//! police du poste porte des pictogrammes (`docs/design/README.md` § 7).

use egui::{
    Align2, CornerRadius, FontId, Painter, Rect, Response, RichText, Sense, Stroke, StrokeKind, Ui,
    WidgetInfo, WidgetType, pos2, vec2,
};

use super::Panel;
use crate::look::ACCENT;
use crate::window::style::{
    BRIGHT, DETAIL, HEADING, HOVER, HOVER_EDGE, IDLE, IDLE_EDGE, MUTED, ON_ACCENT, SIDE, TITLE,
};

/// La hauteur d'une grande action.
const TALL: f32 = 72.0;
/// Le côté de la case de son icône.
const BADGE: f32 = 40.0;
/// Le trait d'une icône.
const LINE: f32 = 1.5;

/// Une grande action : son nom, ce qu'elle fait, son raccourci, le panneau
/// qu'elle déplie.
struct Action {
    title: &'static str,
    detail: &'static str,
    keys: &'static str,
    panel: Panel,
}

const ACTIONS: [Action; 2] = [
    Action {
        title: "Nouveau projet",
        detail: "YouTube, TikTok, carré ou Instagram",
        keys: "Ctrl+N",
        panel: Panel::Create,
    },
    Action {
        title: "Ouvrir un projet",
        detail: "Un fichier .svarog, ou dépose-le ici",
        keys: "Ctrl+O",
        panel: Panel::Open,
    },
];

/// La marque, son nom et sa phrase.
pub(super) fn brand(ui: &mut Ui) {
    ui.horizontal(|ui| {
        let (rect, _) = ui.allocate_exact_size(vec2(44.0, 44.0), Sense::hover());
        let painter = ui.painter();
        painter.rect_filled(rect, CornerRadius::same(8), ACCENT);
        let font = FontId::proportional(24.0);
        painter.text(rect.center(), Align2::CENTER_CENTER, "S", font, ON_ACCENT);
        ui.add_space(4.0);
        ui.vertical(|ui| {
            ui.spacing_mut().item_spacing.y = 4.0;
            ui.label(RichText::new("Svarog").size(TITLE).color(BRIGHT));
            let phrase = "Monte, sous-titre et publie tes vidéos, avec l'agent à tes côtés.";
            ui.label(RichText::new(phrase).color(MUTED));
        });
    });
}

/// Les deux grandes actions, côte à côte ; le panneau de celle qu'un clic
/// vient de choisir.
pub(super) fn actions(ui: &mut Ui, unfolded: Option<Panel>) -> Option<Panel> {
    let gap = 12.0;
    let width = ((ui.available_width() - gap) / 2.0).max(120.0);
    let mut chosen = None;
    ui.horizontal(|ui| {
        ui.spacing_mut().item_spacing.x = gap;
        for action in &ACTIONS {
            let selected = unfolded == Some(action.panel);
            if tile(ui, action, selected, width).clicked() {
                chosen = Some(action.panel);
            }
        }
    });
    chosen
}

/// Une grande action, de `width` de large, allumée si son panneau est
/// déplié.
fn tile(ui: &mut Ui, action: &Action, selected: bool, width: f32) -> Response {
    let (rect, response) = ui.allocate_exact_size(vec2(width, TALL), Sense::click());
    response.widget_info(|| WidgetInfo::selected(WidgetType::Button, true, selected, action.title));
    let lit = ui
        .ctx()
        .animate_bool_with_time(response.id, response.hovered(), 0.12);
    let painter = ui.painter();
    let fill = IDLE.lerp_to_gamma(HOVER, lit);
    let edge = if selected {
        Stroke::new(2.0, ACCENT)
    } else {
        Stroke::new(1.0, IDLE_EDGE.lerp_to_gamma(HOVER_EDGE, lit))
    };
    painter.rect(rect, CornerRadius::same(6), fill, edge, StrokeKind::Inside);
    let center = pos2(rect.left() + 16.0 + BADGE / 2.0, rect.center().y);
    let badge = Rect::from_center_size(center, vec2(BADGE, BADGE));
    let (back, ink) = if selected {
        (ACCENT, ON_ACCENT)
    } else {
        (SIDE, BRIGHT)
    };
    painter.rect_filled(badge, CornerRadius::same(6), back);
    let line = Stroke::new(LINE, ink);
    match action.panel {
        Panel::Create => plus(painter, badge, line),
        Panel::Open => folder(painter, badge, line),
    }
    words(painter, rect, action);
    response.on_hover_text(format!("{} · {}", action.title, action.keys))
}

/// Le nom, ce que fait l'action, et son raccourci au bord droit.
fn words(painter: &Painter, rect: Rect, action: &Action) {
    let left = rect.left() + 16.0 + BADGE + 12.0;
    let middle = rect.center().y;
    let title = FontId::proportional(HEADING + 2.0);
    painter.text(
        pos2(left, middle - 8.0),
        Align2::LEFT_CENTER,
        action.title,
        title,
        BRIGHT,
    );
    let small = FontId::proportional(DETAIL);
    painter.text(
        pos2(left, middle + 10.0),
        Align2::LEFT_CENTER,
        action.detail,
        small,
        MUTED,
    );
    if rect.width() > 360.0 {
        let galley =
            painter.layout_no_wrap(action.keys.to_owned(), FontId::proportional(DETAIL), MUTED);
        let size = galley.size() + vec2(12.0, 8.0);
        let back = Rect::from_min_size(
            pos2(rect.right() - 16.0 - size.x, middle - size.y / 2.0),
            size,
        );
        painter.rect_filled(back, CornerRadius::same(4), SIDE);
        painter.galley(back.center() - galley.size() / 2.0, galley, MUTED);
    }
}

/// Un « + », au centre de `badge`.
fn plus(painter: &Painter, badge: Rect, line: Stroke) {
    let center = badge.center();
    painter.line_segment([center - vec2(8.0, 0.0), center + vec2(8.0, 0.0)], line);
    painter.line_segment([center - vec2(0.0, 8.0), center + vec2(0.0, 8.0)], line);
}

/// Un dossier, au centre de `badge` : son onglet, puis son corps.
fn folder(painter: &Painter, badge: Rect, line: Stroke) {
    let body = Rect::from_center_size(badge.center() + vec2(0.0, 2.0), vec2(16.0, 12.0));
    let tab = Rect::from_min_size(body.left_top() - vec2(0.0, 3.0), vec2(7.0, 4.0));
    painter.rect_stroke(tab, CornerRadius::same(1), line, StrokeKind::Middle);
    painter.rect_stroke(body, CornerRadius::same(2), line, StrokeKind::Middle);
}
