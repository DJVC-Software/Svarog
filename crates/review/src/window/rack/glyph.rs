//! Les icônes des commandes d'une piste, tracées au pinceau dans un carré
//! de douze points : un haut-parleur, un cadenas, une croix, et le « S »
//! du solo (SV-413), une lettre que toute police porte, dans un cadre, et
//! le casque de la piste guide (SV-485).

use egui::{Color32, Painter, Pos2, Shape, Stroke, pos2, vec2};

/// Le demi-côté du carré où une icône se trace.
const HALF: f32 = 6.0;
/// L'épaisseur d'un trait.
const LINE: f32 = 1.4;

/// Une icône.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum Glyph {
    /// La bascule muette : barré quand la piste se tait, vrai alors, des
    /// ondes sinon.
    Speaker(bool),
    /// La bascule du verrou : fermé quand la piste est verrouillée, vrai
    /// alors, l'anse ouverte sinon.
    Padlock(bool),
    /// Le retrait.
    Cross,
    /// La bascule du solo, la lettre « S » dans un cadre arrondi ; plein
    /// quand la piste est en solo, vrai alors.
    Solo(bool),
    /// La bascule de la piste guide, un casque : on l'écoute, on ne
    /// l'exporte pas ; les écouteurs pleins quand elle l'est, vrai alors.
    Guide(bool),
}

impl Glyph {
    /// L'icône centrée en `at`, de la teinte `color`.
    pub(super) fn paint(self, painter: &Painter, at: Pos2, color: Color32) {
        let stroke = Stroke::new(LINE, color);
        match self {
            Self::Speaker(muted) => speaker(painter, at, stroke, muted),
            Self::Padlock(locked) => padlock(painter, at, stroke, locked),
            Self::Cross => cross(painter, at, stroke, HALF * 0.7),
            Self::Solo(on) => solo(painter, at, stroke, on),
            Self::Guide(on) => headphones(painter, at, stroke, on),
        }
    }
}

/// Le haut-parleur : sa caisse, son pavillon, puis une croix s'il se tait,
/// deux ondes sinon.
fn speaker(painter: &Painter, at: Pos2, stroke: Stroke, muted: bool) {
    let left = at.x - HALF;
    let body = [
        pos2(left, at.y - 2.0),
        pos2(left + 3.0, at.y - 2.0),
        pos2(left + 6.5, at.y - 5.5),
        pos2(left + 6.5, at.y + 5.5),
        pos2(left + 3.0, at.y + 2.0),
        pos2(left, at.y + 2.0),
    ];
    painter.add(Shape::convex_polygon(
        body.to_vec(),
        stroke.color,
        Stroke::NONE,
    ));
    let side = pos2(at.x + 3.5, at.y);
    if muted {
        cross(painter, side, stroke, 2.5);
        return;
    }
    for radius in [2.5, 5.0] {
        painter.add(Shape::line(
            arc(pos2(at.x + 0.5, at.y), radius, -0.9, 0.9),
            stroke,
        ));
    }
}

/// Le cadenas : son corps plein, et son anse, fermée s'il est verrouillé,
/// levée et décalée sinon.
fn padlock(painter: &Painter, at: Pos2, stroke: Stroke, locked: bool) {
    let body = egui::Rect::from_center_size(pos2(at.x, at.y + 2.5), vec2(10.0, 7.0));
    painter.rect_filled(body, 1.5, stroke.color);
    let (center, lift) = if locked {
        (pos2(at.x, body.top()), 0.0)
    } else {
        (pos2(at.x + 3.0, body.top() - 2.0), 2.0)
    };
    let mut shackle = arc(
        pos2(center.x, center.y - 2.0),
        3.0,
        -std::f32::consts::PI,
        0.0,
    );
    shackle.insert(0, pos2(center.x - 3.0, center.y + lift));
    if locked {
        shackle.push(pos2(center.x + 3.0, center.y));
    }
    painter.add(Shape::line(shackle, stroke));
}

/// Une croix de demi-côté `half`, centrée en `at`.
fn cross(painter: &Painter, at: Pos2, stroke: Stroke, half: f32) {
    painter.line_segment([at + vec2(-half, -half), at + vec2(half, half)], stroke);
    painter.line_segment([at + vec2(-half, half), at + vec2(half, -half)], stroke);
}

/// Les points d'un arc de rayon `radius` autour de `center`, de l'angle
/// `from` à `to` en radians, l'axe des abscisses à zéro et les ordonnées
/// vers le bas comme à l'écran.
fn arc(center: Pos2, radius: f32, from: f32, to: f32) -> Vec<Pos2> {
    const STEPS: u8 = 10;
    (0..=STEPS)
        .map(|step| {
            let angle = from + (to - from) * f32::from(step) / f32::from(STEPS);
            center + vec2(angle.cos(), angle.sin()) * radius
        })
        .collect()
}

/// Le « S » du solo dans son cadre ; le cadre plein, la lettre sombre,
/// quand la piste est en solo.
fn solo(painter: &Painter, at: Pos2, stroke: Stroke, on: bool) {
    let frame = egui::Rect::from_center_size(at, vec2(HALF * 2.2, HALF * 2.2));
    let ink = if on {
        painter.rect_filled(frame, 3.0, stroke.color);
        painter.ctx().global_style().visuals.extreme_bg_color
    } else {
        painter.rect_stroke(frame, 3.0, stroke, egui::StrokeKind::Inside);
        stroke.color
    };
    let font = egui::FontId::proportional(10.0);
    painter.text(at, egui::Align2::CENTER_CENTER, "S", font, ink);
}

/// Le casque : son arceau, et ses deux écouteurs, pleins quand la piste
/// est guide, tracés sinon.
fn headphones(painter: &Painter, at: Pos2, stroke: Stroke, on: bool) {
    let band = arc(
        pos2(at.x, at.y + 1.0),
        HALF - 1.0,
        -std::f32::consts::PI,
        0.0,
    );
    painter.add(Shape::line(band, stroke));
    for side in [-1.0, 1.0] {
        let cup = egui::Rect::from_center_size(
            pos2(at.x + side * (HALF - 1.0), at.y + 3.0),
            vec2(3.0, 5.0),
        );
        if on {
            painter.rect_filled(cup, 1.0, stroke.color);
        } else {
            painter.rect_stroke(cup, 1.0, stroke, egui::StrokeKind::Inside);
        }
    }
}
