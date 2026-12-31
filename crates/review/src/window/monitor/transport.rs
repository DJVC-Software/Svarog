//! La barre de transport sous l'image du moniteur (SV-384, SV-410), comme
//! celle de Premiere, Resolve ou `CapCut` : à gauche l'instant de la tête
//! de lecture, gros, et la durée du montage ; au centre aller au début,
//! image précédente, lire ou arrêter, image suivante, aller à la fin ; à
//! droite, discret, ce que l'image montre (`composé` ou `lecture`) et où en
//! est le rendu d'une lecture (`aside.rs`).
//!
//! **Les boutons font ce que font les touches** (`keys.rs`) : Début, flèche
//! gauche, Espace, flèche droite, Fin. Le survol le dit.
//!
//! **La boucle et la vitesse après la durée** (SV-481, `shuttle.rs`) : le bouton Boucle, allumé quand elle est mise, et la
//! vitesse de la lecture qui défile, « ×4 » ou « arrière ×2 ».
//!
//! **Des icônes tracées, pas des glyphes** : la police du système ne
//! garantit ni triangle ni carré (`rack/glyph.rs`). Chaque nœud porte son
//! libellé.

use egui::{
    Align2, Color32, FontId, Painter, Pos2, Rect, Sense, Shape, Stroke, Ui, WidgetInfo, WidgetType,
    pos2, vec2,
};
use svarog_timeline::Timecode;

use super::super::keys::Leap;
use super::super::style::MUTED;
use super::super::timeline::labeled;
use super::{aside, shuttle};
use crate::domain::Shuttle;
use crate::look::ACCENT;

/// Le libellé du bouton de lecture à l'arrêt.
pub(in crate::window) const PLAY: &str = "Lire";
/// Son libellé pendant la lecture.
pub(in crate::window) const STOP: &str = "Arrêter";
/// Le bouton qui mène au début du montage.
pub(in crate::window) const START: &str = "Aller au début";
/// Le bouton qui recule d'une image.
pub(in crate::window) const BACK: &str = "Image précédente";
/// Le bouton qui avance d'une image.
pub(in crate::window) const FORWARD: &str = "Image suivante";
/// Le bouton qui mène à la fin du montage.
pub(in crate::window) const END: &str = "Aller à la fin";

/// La hauteur de la barre, en points.
pub(super) const HEIGHT: f32 = 48.0;
/// Le côté d'un bouton de saut.
pub(super) const STEP: f32 = 28.0;
/// Le diamètre du bouton de lecture.
const ROUND: f32 = 34.0;
pub(super) const BRIGHT: Color32 = Color32::from_gray(235);
pub(super) const QUIET: Color32 = Color32::from_gray(170);
/// La demi-largeur du groupe des boutons, du centre du disque au bord du
/// dernier saut.
const HALF: f32 = ROUND / 2.0 + 6.0 + STEP + 4.0 + STEP;
/// L'écart entre la durée et le premier bouton.
const GAP: f32 = 12.0;
/// L'encre du triangle sur le disque de lecture.
const INK: Color32 = Color32::from_rgb(8, 38, 27);

/// Ce qu'un bouton de la barre demande.
#[derive(Debug, Clone, Copy)]
pub(super) enum Press {
    /// Lire depuis la tête de lecture, ou arrêter.
    Toggle,
    /// Mener la tête de lecture.
    Leap(Leap),
    /// Mettre la boucle, ou l'ôter (SV-481).
    Loop,
}

/// Ce que la barre montre.
pub(super) struct Clock<'a> {
    pub(super) playhead: Timecode,
    pub(super) duration: Timecode,
    /// Vrai si la lecture se prépare ou défile.
    pub(super) on: bool,
    /// `composé` ou `lecture`.
    pub(super) kind: &'a str,
    /// Où en est le rendu d'une lecture, ou ce qui l'a empêchée.
    pub(super) status: Option<String>,
    /// Le sens et la vitesse de la lecture qui défile.
    pub(super) shuttle: Option<Shuttle>,
    /// La boucle est mise.
    pub(super) looping: bool,
}

/// La barre dans `strip` ; ce qu'un de ses boutons demande.
pub(super) fn show(ui: &Ui, strip: Rect, clock: &Clock<'_>) -> Option<Press> {
    ui.painter().line_segment(
        [strip.left_top(), strip.right_top()],
        Stroke::new(1.0, Color32::from_gray(40)),
    );
    let after_time = time(ui, strip, clock);
    let start = pos2(after_time + GAP, strip.center().y);
    let (looped, after_time) = shuttle::show(ui, start, (clock.looping, clock.shuttle));
    let center = centered(strip, after_time);
    let mut said = vec![clock.kind.to_owned()];
    said.extend(clock.status.clone());
    aside::show(ui, strip, &said, center.x + HALF + aside::GAP);
    let steps = [
        (-2.0_f32, Leap::Start, START, "Début"),
        (-1.0, Leap::Frame(-1), BACK, "←"),
        (1.0, Leap::Frame(1), FORWARD, "→"),
        (2.0, Leap::End, END, "Fin"),
    ];
    let mut pressed = None;
    for (rank, leap, label, key) in steps {
        let offset = rank.signum() * (ROUND / 2.0 + 6.0 + STEP / 2.0)
            + (rank - rank.signum()) * (STEP + 4.0);
        let place = Rect::from_center_size(center + vec2(offset, 0.0), vec2(STEP, STEP));
        if button(ui, place, (label, key), |painter, at, ink| {
            icon(painter, at, leap, ink);
        }) {
            pressed = Some(Press::Leap(leap));
        }
    }
    let place = Rect::from_center_size(center, vec2(ROUND, ROUND));
    if play(ui, place, clock.on) {
        pressed = Some(Press::Toggle);
    }
    if looped {
        pressed = Some(Press::Loop);
    }
    pressed
}

/// Le centre du groupe des boutons dans `strip`, la durée finissant en
/// `after_time` : au milieu tant que la place le permet ; sur un moniteur
/// étroit, poussé à droite de la durée plutôt que posé dessus (SV-466).
fn centered(strip: Rect, after_time: f32) -> Pos2 {
    let x = strip.center().x.max(after_time + GAP + HALF);
    pos2(x, strip.center().y)
}

/// L'instant de la tête de lecture, puis la durée du montage ; rend le
/// bord droit de la durée.
fn time(ui: &Ui, strip: Rect, clock: &Clock<'_>) -> f32 {
    let painter = ui.painter();
    let at = pos2(strip.left() + 4.0, strip.center().y);
    let now = clock.playhead.to_string();
    let drawn = painter.text(
        at,
        Align2::LEFT_CENTER,
        &now,
        FontId::proportional(20.0),
        BRIGHT,
    );
    // Nommé à part : la règle de la timeline porte déjà le même instant.
    let said = format!("Tête de lecture {now}");
    labeled(ui, ui.id().with("tete-de-lecture"), drawn, &said);
    let total = format!("/ {}", clock.duration);
    let after = pos2(drawn.right() + 8.0, strip.center().y + 2.0);
    let drawn = painter.text(
        after,
        Align2::LEFT_CENTER,
        &total,
        FontId::proportional(13.0),
        MUTED,
    );
    labeled(ui, ui.id().with("duree"), drawn, &total);
    drawn.right()
}

/// Un bouton de saut dans `place`, nommé `label`, sa touche `key` ;
/// `paint` trace son icône. Vrai s'il vient d'être cliqué.
fn button(
    ui: &Ui,
    place: Rect,
    (label, key): (&str, &str),
    paint: impl Fn(&Painter, Pos2, Color32),
) -> bool {
    let response = ui.interact(place, ui.id().with(label), Sense::click());
    response.widget_info(|| WidgetInfo::labeled(WidgetType::Button, true, label));
    if response.hovered() {
        let fill = ui.visuals().widgets.hovered.weak_bg_fill;
        ui.painter().rect_filled(place, 6.0, fill);
    }
    let ink = if response.hovered() { BRIGHT } else { QUIET };
    paint(ui.painter(), place.center(), ink);
    response.on_hover_text(format!("{label} ({key})")).clicked()
}

/// Le disque de lecture : un triangle à l'arrêt, un carré pendant la
/// lecture. Vrai s'il vient d'être cliqué.
fn play(ui: &Ui, place: Rect, on: bool) -> bool {
    let label = if on { STOP } else { PLAY };
    let response = ui.interact(place, ui.id().with("lecture"), Sense::click());
    response.widget_info(|| WidgetInfo::labeled(WidgetType::Button, true, label));
    let fill = if response.hovered() {
        ACCENT.gamma_multiply(1.15)
    } else {
        ACCENT
    };
    let painter = ui.painter();
    let center = place.center();
    painter.circle_filled(center, ROUND / 2.0, fill);
    if on {
        painter.rect_filled(Rect::from_center_size(center, vec2(11.0, 11.0)), 1.5, INK);
    } else {
        triangle(painter, center + vec2(1.5, 0.0), 1.0, (7.0, INK));
    }
    response
        .on_hover_text(format!("{label} (Espace)"))
        .clicked()
}

/// L'icône d'un saut : une barre et un triangle tournés vers où il mène.
fn icon(painter: &Painter, at: Pos2, leap: Leap, ink: Color32) {
    let (toward, bar_side) = match leap {
        Leap::Start => (-1.0, -1.0),
        Leap::End => (1.0, 1.0),
        Leap::Frame(count) if count < 0 => (-1.0, 1.0),
        _ => (1.0, -1.0),
    };
    triangle(painter, at + vec2(-bar_side * 1.5, 0.0), toward, (5.0, ink));
    let x = at.x + bar_side * 5.5;
    painter.line_segment(
        [pos2(x, at.y - 5.5), pos2(x, at.y + 5.5)],
        Stroke::new(2.0, ink),
    );
}

/// Un triangle de demi-hauteur `size`, centré en `at`, pointé vers la
/// droite si `toward` est positif, vers la gauche sinon.
fn triangle(painter: &Painter, at: Pos2, toward: f32, (size, ink): (f32, Color32)) {
    let tip = toward * size * 0.9;
    let points = vec![
        pos2(at.x - tip, at.y - size),
        pos2(at.x + tip, at.y),
        pos2(at.x - tip, at.y + size),
    ];
    painter.add(Shape::convex_polygon(points, ink, Stroke::NONE));
}

#[cfg(test)]
mod tests {
    use egui::{Rect, pos2};

    use super::{GAP, HALF, centered};

    #[test]
    fn the_buttons_stay_centered_when_there_is_room() {
        let strip = Rect::from_min_max(pos2(0.0, 0.0), pos2(800.0, 48.0));
        assert!((centered(strip, 200.0).x - 400.0).abs() < f32::EPSILON);
    }

    #[test]
    fn on_a_narrow_monitor_the_buttons_move_right_of_the_duration() {
        let strip = Rect::from_min_max(pos2(0.0, 0.0), pos2(480.0, 48.0));
        let after_time = 230.0;
        let left = centered(strip, after_time).x - HALF;
        assert!(left >= after_time + GAP, "{left} recouvre {after_time}");
    }
}
