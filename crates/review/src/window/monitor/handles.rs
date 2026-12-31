//! Le cadre d'un clip et ses poignées, dessinés sur l'image du moniteur
//! (SV-402), au vert du thème (`look.rs`) ; et les nœuds de l'arbre qui
//! les nomment, que le harnais et un lecteur d'écran trouvent.
//!
//! **Un trait sombre sous chaque trait clair** : l'image derrière peut
//! être de n'importe quelle couleur, le vert seul s'y perdrait sur un
//! feuillage.
//!
//! **Un cadre qui ne se prend pas n'a pas de poignées** : sur une piste
//! verrouillée ou pendant un appel en vol, le cadre se dessine en gris,
//! seul.

use egui::{Color32, CursorIcon, Id, Rect, Shape, Stroke, Ui, vec2};

use super::super::style::MUTED;
use super::super::timeline::labeled;
use super::outline::{Grab, Outline, REACH};
use crate::look::ACCENT;

/// Le nœud de l'intérieur du cadre.
pub(super) const BODY: &str = "Cadre du clip";
/// Le nœud de la poignée de rotation.
pub(super) const TURN: &str = "Rotation du clip";
/// Les nœuds des coins, du haut à gauche dans le sens horaire.
pub(super) const CORNERS: [&str; 4] = [
    "Coin haut gauche",
    "Coin haut droit",
    "Coin bas droit",
    "Coin bas gauche",
];

/// Le sombre sous les traits.
const SHADE: Color32 = Color32::from_black_alpha(150);
/// Le rayon d'une poignée de coin, en points.
const KNOB: f32 = 4.5;

/// `outline` dessiné, avec ses poignées si `open`, et ses nœuds.
pub(super) fn paint(ui: &Ui, outline: &Outline, open: bool) {
    let painter = ui.painter();
    let color = if open { ACCENT } else { MUTED };
    let corners = outline.corners().to_vec();
    painter.add(Shape::closed_line(corners.clone(), Stroke::new(3.0, SHADE)));
    painter.add(Shape::closed_line(corners, Stroke::new(1.5, color)));
    let id = ui.id().with("cadre");
    let bounds = Rect::from_points(&outline.corners());
    labeled(ui, id.with(BODY), bounds, BODY);
    if !open {
        return;
    }
    let [top, knob] = outline.stem();
    painter.line_segment([top, knob], Stroke::new(3.0, SHADE));
    painter.line_segment([top, knob], Stroke::new(1.5, color));
    painter.circle(
        knob,
        KNOB + 1.5,
        Color32::from_gray(16),
        Stroke::new(2.0, color),
    );
    painter.circle_filled(knob, 2.0, color);
    labeled(ui, id.with(TURN), around(knob), TURN);
    for (corner, label) in outline.corners().into_iter().zip(CORNERS) {
        painter.circle(corner, KNOB + 1.0, SHADE, Stroke::NONE);
        painter.circle(
            corner,
            KNOB,
            color,
            Stroke::new(1.0, Color32::from_gray(16)),
        );
        labeled(ui, id.with(label), around(corner), label);
    }
}

/// Le curseur qui dit ce que `grab` fait ; `held` pendant le glissé.
pub(super) fn cursor(grab: Grab, held: bool) -> CursorIcon {
    match grab {
        Grab::Body => CursorIcon::Move,
        Grab::Corner(rank) if rank % 2 == 0 => CursorIcon::ResizeNwSe,
        Grab::Corner(_) => CursorIcon::ResizeNeSw,
        Grab::Turn if held => CursorIcon::Grabbing,
        Grab::Turn => CursorIcon::Grab,
    }
}

/// La place où le pointeur prend une poignée centrée en `at`.
fn around(at: egui::Pos2) -> Rect {
    Rect::from_center_size(at, vec2(REACH, REACH) * 2.0)
}

/// L'identifiant de l'aire du moniteur que le cadre écoute.
pub(super) fn area(ui: &Ui) -> Id {
    ui.id().with("cadre-aire")
}
