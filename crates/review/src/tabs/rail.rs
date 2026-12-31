//! La barre des onglets (SV-369), étroite, à gauche de la fenêtre : posée
//! avant tout autre panneau, elle reste à sa place sur l'accueil comme sur
//! l'écran de montage, et ne prend à ce dernier que sa largeur.
//!
//! **Un onglet se détache** (SV-456) par son clic droit, « Ouvrir dans une
//! fenêtre », ou en le tirant hors de la barre (`unhook.rs`). Détaché, il
//! reste dans la barre, marqué d'une petite fenêtre ; un clic y montre sa
//! fenêtre, et son clic droit l'y rattache.
//!
//! Les icônes sont tracées : la police est celle du système
//! (`look.rs`), et rien ne dit qu'elle porte des pictogrammes.

use egui::{
    Align2, Color32, CornerRadius, FontId, Frame, Painter, Panel, Pos2, Rect, Sense, Shape, Stroke,
    Ui, Vec2, WidgetInfo, WidgetType, pos2, vec2,
};

use super::config::{Tab, TabsConfig};
use super::unhook;
use crate::split::{Pane, tear};

/// La largeur de la barre, en points.
const WIDTH: f32 = 78.0;
/// La hauteur d'un onglet dans la barre.
const CELL: f32 = 62.0;
/// La hauteur de la marque de Svarog, en tête de barre.
const BRAND: f32 = 66.0;
/// Le temps d'un survol qui s'allume ou s'éteint, en secondes.
const FADE: f32 = 0.12;
const FILL: Color32 = Color32::from_gray(20);
const EDGE: Color32 = Color32::from_gray(44);
/// La teinte de Svarog : la marque, l'onglet regardé et son icône.
const ACCENT: Color32 = Color32::from_rgb(79, 209, 165);
const INK: Color32 = Color32::from_rgb(8, 38, 27);
const QUIET: Color32 = Color32::from_gray(135);
const BRIGHT: Color32 = Color32::from_gray(240);

/// Ce qu'un geste sur la barre demande.
#[derive(Debug, Clone, Copy, PartialEq)]
pub(super) enum Rail {
    /// Regarder l'onglet : sa page, ou sa fenêtre s'il en a une.
    Pick(Tab),
    /// L'ouvrir dans sa fenêtre, en ce point du bureau si on le sait.
    Detach(Tab, Option<Pos2>),
    /// Le rattacher à la fenêtre principale.
    Attach(Tab),
    /// Tout rattacher.
    AttachAll,
}

/// La barre ; ce qu'un clic, un clic droit ou un glissé y demande.
pub(super) fn show(ui: &mut Ui, config: &TabsConfig, current: Tab) -> Option<Rail> {
    Panel::left("onglets")
        .resizable(false)
        .exact_size(WIDTH)
        .frame(Frame::new().fill(FILL).stroke(Stroke::new(1.0, EDGE)))
        .show(ui, |ui| {
            ui.spacing_mut().item_spacing.y = 2.0;
            brand(ui);
            let mut asked = None;
            let layout = config.layout();
            let any = !layout.windows().is_empty();
            for (rank, tab) in config.shown().into_iter().enumerate() {
                let away = layout.holds(Pane::of(tab));
                let state = (tab == current && !away, away);
                let response = cell(ui, tab, state, rank + 1);
                let here = response.clicked().then_some(Rail::Pick(tab));
                let moved = unhook::dragged(ui, &response, tab, away);
                asked = asked.or(here).or(moved).or(menu(&response, tab, away, any));
            }
            asked
        })
        .inner
}

/// La marque de Svarog, et le trait qui la sépare des onglets.
fn brand(ui: &mut Ui) {
    let (rect, _) = ui.allocate_exact_size(vec2(WIDTH, BRAND), Sense::hover());
    let painter = ui.painter();
    let mark = Rect::from_center_size(rect.center(), Vec2::splat(34.0));
    painter.rect_filled(mark, CornerRadius::same(9), ACCENT);
    painter.text(
        mark.center(),
        Align2::CENTER_CENTER,
        "S",
        FontId::proportional(19.0),
        INK,
    );
    let y = rect.bottom() - 1.0;
    painter.line_segment(
        [pos2(rect.left() + 16.0, y), pos2(rect.right() - 16.0, y)],
        Stroke::new(1.0, EDGE),
    );
    ui.add_space(6.0);
}

/// Le clic droit d'un onglet : l'ouvrir dans sa fenêtre ou l'y
/// rattacher, et tout rattacher si `any` fenêtre est détachée.
fn menu(response: &egui::Response, tab: Tab, away: bool, any: bool) -> Option<Rail> {
    let mut asked = None;
    response.context_menu(|ui| {
        let (label, rail) = if away {
            ("Rattacher à cette fenêtre", Rail::Attach(tab))
        } else {
            ("Ouvrir dans une fenêtre", Rail::Detach(tab, None))
        };
        if ui.button(label).clicked() {
            asked = Some(rail);
        }
        ui.separator();
        if ui
            .add_enabled(any, egui::Button::new("Tout rattacher"))
            .clicked()
        {
            asked = Some(Rail::AttachAll);
        }
    });
    asked
}

/// Un onglet de la barre, choisi ou détaché selon `(selected, away)`,
/// `rank` son raccourci.
fn cell(ui: &mut Ui, tab: Tab, (selected, away): (bool, bool), rank: usize) -> egui::Response {
    let (rect, response) = ui.allocate_exact_size(vec2(WIDTH, CELL), Sense::click_and_drag());
    response.widget_info(|| {
        WidgetInfo::selected(WidgetType::SelectableLabel, true, selected, tab.name())
    });
    let lit = ui
        .ctx()
        .animate_bool_with_time(response.id, response.hovered(), FADE);
    let painter = ui.painter();
    let pad = rect.shrink2(vec2(8.0, 3.0));
    let back = if selected {
        ACCENT.gamma_multiply(0.16)
    } else {
        Color32::WHITE.gamma_multiply(0.06 * lit)
    };
    painter.rect_filled(pad, CornerRadius::same(10), back);
    if selected {
        let mark =
            Rect::from_min_size(pos2(rect.left(), rect.top() + 16.0), vec2(3.0, CELL - 32.0));
        painter.rect_filled(mark, CornerRadius::same(2), ACCENT);
    }
    let ink = if selected {
        ACCENT
    } else {
        QUIET.lerp_to_gamma(BRIGHT, lit * 0.6)
    };
    label(ui, (tab, rect), (selected, away), ink);
    response.on_hover_text(hint(tab, away, rank))
}

/// L'icône et le nom de `tab` dans `rect`, encre `ink`, et la marque des
/// deux fenêtres s'il est détaché.
fn label(ui: &Ui, (tab, rect): (Tab, Rect), (selected, away): (bool, bool), ink: Color32) {
    icon(ui, tab, pos2(rect.center().x, rect.top() + 23.0), ink);
    let text = if selected { BRIGHT } else { ink };
    let painter = ui.painter();
    painter.text(
        pos2(rect.center().x, rect.bottom() - 15.0),
        Align2::CENTER_CENTER,
        tab.name(),
        FontId::proportional(10.5),
        text,
    );
    if away {
        let corner = pos2(rect.right() - 17.0, rect.top() + 9.0);
        tear::mark(painter, corner, (ink, FILL));
    }
}

/// L'infobulle d'un onglet, détaché ou non, et son raccourci.
fn hint(tab: Tab, away: bool, rank: usize) -> String {
    if away {
        format!("{} · dans sa fenêtre · Ctrl+{rank}", tab.name())
    } else {
        format!("{} · Ctrl+{rank}", tab.name())
    }
}

/// L'icône de `tab`, centrée sur `at`.
fn icon(ui: &Ui, tab: Tab, at: Pos2, ink: Color32) {
    let painter = ui.painter();
    let line = Stroke::new(1.6, ink);
    match tab {
        Tab::Editing => timeline(painter, at, ink),
        Tab::Broadcast => antenna(painter, at, line),
        Tab::Converter => download(painter, at, line),
        Tab::Settings => sliders(painter, at, line),
    }
}

/// Une timeline : trois pistes décalées et la tête de lecture.
fn timeline(painter: &Painter, at: Pos2, ink: Color32) {
    for (y, from, to) in [(-7.0, -12.0, 2.0), (0.0, -6.0, 12.0), (7.0, -12.0, 6.0)] {
        let clip = Rect::from_min_max(at + vec2(from, y - 2.0), at + vec2(to, y + 2.0));
        painter.rect_filled(clip, CornerRadius::same(2), ink);
    }
    let head = Stroke::new(1.5, ink.gamma_multiply(0.7));
    painter.line_segment([at + vec2(-1.0, -12.0), at + vec2(-1.0, 12.0)], head);
}

/// Une antenne qui émet : un mât, sa tête, et deux ondes de chaque côté.
fn antenna(painter: &Painter, at: Pos2, line: Stroke) {
    let head = at + vec2(0.0, -3.0);
    painter.circle_filled(head, 2.6, line.color);
    painter.line_segment([head, at + vec2(0.0, 11.0)], line);
    for radius in [6.5_f32, 11.0] {
        for side in [-1.0_f32, 1.0] {
            // Un arc de 70° tourné vers l'extérieur, de part et d'autre.
            let points = (0u8..=6)
                .map(|step| {
                    let angle = (f32::from(step) / 6.0 - 0.5) * 1.22;
                    head + vec2(side * angle.cos(), angle.sin()) * radius
                })
                .collect();
            painter.add(Shape::line(points, line));
        }
    }
}

/// Une flèche qui descend sur un plateau : télécharger.
fn download(painter: &Painter, at: Pos2, line: Stroke) {
    painter.line_segment([at + vec2(0.0, -10.0), at + vec2(0.0, 4.0)], line);
    let head = [vec2(-6.0, -2.0), vec2(0.0, 4.0), vec2(6.0, -2.0)];
    let tray = [
        vec2(-11.0, 4.0),
        vec2(-11.0, 9.0),
        vec2(11.0, 9.0),
        vec2(11.0, 4.0),
    ];
    for points in [&head[..], &tray[..]] {
        let points = points.iter().map(|offset| at + *offset).collect();
        painter.add(Shape::line(points, line));
    }
}

/// Trois curseurs sur leurs glissières.
fn sliders(painter: &Painter, at: Pos2, line: Stroke) {
    for (y, x) in [(-7.0, -4.0), (0.0, 5.0), (7.0, -1.0)] {
        painter.line_segment([at + vec2(-11.0, y), at + vec2(11.0, y)], line);
        painter.circle_filled(at + vec2(x, y), 3.0, line.color);
    }
}
