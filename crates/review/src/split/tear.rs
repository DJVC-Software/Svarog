//! Tirer pour détacher (SV-456) : un onglet de la barre, ou l'en-tête d'un
//! panneau du montage, tiré puis lâché assez loin ouvre sa fenêtre sous
//! le pointeur. Pendant le glissé, une étiquette suit le pointeur et dit
//! ce que le lâcher fera.
//!
//! **Lâché hors de la fenêtre**, le pointeur peut n'être plus connu
//! d'egui : la dernière position vue pendant le glissé, retenue dans sa
//! mémoire, dit où il allait. Sous X11, le système suit encore le
//! pointeur hors de la fenêtre tant que le bouton est tenu.

use egui::{
    Align2, Color32, CornerRadius, FontId, Id, LayerId, Order, Painter, Pos2, Rect, Response,
    Stroke, StrokeKind, Ui, pos2, vec2,
};

use super::pane::Pane;

const ACCENT: Color32 = Color32::from_rgb(79, 209, 165);
const CARD: Color32 = Color32::from_gray(38);
const IDLE_EDGE: Color32 = Color32::from_gray(58);
const BRIGHT: Color32 = Color32::from_gray(236);
const MUTED: Color32 = Color32::from_gray(140);
/// Ce que l'étiquette dit quand le lâcher détacherait.
const LEAVE: &str = "Lâcher : ouvrir dans une fenêtre";

/// Un glissé lâché assez loin pour détacher.
#[derive(Debug, Clone, Copy)]
pub(crate) struct Torn {
    /// Le coin du bureau où ouvrir la fenêtre ; inconnu si le système ne
    /// dit pas où est celle où l'on tirait.
    pub(crate) at: Option<Pos2>,
}

/// Le glissé de `pane` que `response` vient de lâcher là où `far` le dit
/// assez loin ; `None` sans lâcher assez loin. `hint` dit ce que tirer fera, tant qu'on est trop près.
pub(crate) fn torn(
    ui: &Ui,
    (response, pane): (&Response, Pane),
    far: impl Fn(Pos2) -> bool,
    hint: &str,
) -> Option<Torn> {
    let last = response.id.with("dernier point tiré");
    if response.dragged()
        && let Some(at) = ui.ctx().pointer_latest_pos()
    {
        ui.ctx().data_mut(|data| data.insert_temp(last, at));
        let out = far(at);
        ghost(ui, pane, at, (if out { LEAVE } else { hint }, out));
    }
    if !response.drag_stopped() {
        return None;
    }
    let seen: Option<Pos2> = ui.ctx().data_mut(|data| data.remove_temp(last));
    let at = ui.ctx().pointer_latest_pos().or(seen)?;
    far(at).then(|| Torn {
        at: desktop(ui, pane, at),
    })
}

/// Vrai si `at` est hors de la fenêtre de `ui`.
pub(crate) fn outside(ui: &Ui, at: Pos2) -> bool {
    !ui.ctx().content_rect().contains(at)
}

/// Le coin de la fenêtre de `pane` lâchée en `at` : sa barre de titre sous
/// le pointeur, en points du bureau ; inconnu si le système ne dit pas
/// où est la fenêtre où l'on tire.
fn desktop(ui: &Ui, pane: Pane, at: Pos2) -> Option<Pos2> {
    let inner = ui.ctx().input(|input| input.viewport().inner_rect)?;
    let grip = vec2(pane.size().x / 2.0, 12.0);
    Some(inner.min + at.to_vec2() - grip)
}

/// L'étiquette de `pane` au pointeur `at`, et `hint` dessous, à l'accent
/// si le lâcher détacherait (`out`).
fn ghost(ui: &Ui, pane: Pane, at: Pos2, (hint, out): (&str, bool)) {
    let layer = LayerId::new(Order::Tooltip, Id::new("pièce tirée"));
    let painter = ui.ctx().layer_painter(layer);
    let card = Rect::from_min_size(at + vec2(12.0, 8.0), vec2(212.0, 48.0));
    painter.rect_filled(card, CornerRadius::same(8), CARD);
    let edge = if out { ACCENT } else { IDLE_EDGE };
    painter.rect_stroke(
        card,
        CornerRadius::same(8),
        Stroke::new(1.0, edge),
        StrokeKind::Inside,
    );
    let left = card.left() + 12.0;
    let name = (pos2(left, card.top() + 16.0), pane.name(), 13.0, BRIGHT);
    let told = (
        pos2(left, card.bottom() - 13.0),
        hint,
        11.0,
        if out { ACCENT } else { MUTED },
    );
    for (at, text, size, ink) in [name, told] {
        painter.text(
            at,
            Align2::LEFT_CENTER,
            text,
            FontId::proportional(size),
            ink,
        );
    }
}

/// La marque d'une fenêtre détachée : deux fenêtres décalées, centrées sur
/// `at`, tracée à l'encre `ink` sur le fond `back`.
pub(crate) fn mark(painter: &Painter, at: Pos2, (ink, back): (Color32, Color32)) {
    let line = Stroke::new(1.2, ink);
    let behind = Rect::from_center_size(at + vec2(-1.5, -1.5), vec2(9.0, 7.0));
    let front = Rect::from_center_size(at + vec2(1.5, 1.5), vec2(9.0, 7.0));
    painter.rect_stroke(behind, CornerRadius::same(1), line, StrokeKind::Middle);
    painter.rect_filled(front, CornerRadius::same(1), back);
    painter.rect_stroke(front, CornerRadius::same(1), line, StrokeKind::Middle);
}
