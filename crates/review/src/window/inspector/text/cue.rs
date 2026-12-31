//! Une vignette de geste (SV-427) : un « Aa » qui joue l'entrée choisie
//! au survol, en boucle, et se tient en place au repos ; son nom dessous.
//!
//! **La pose imite le rendu** (`render/compile/text/motion.rs`) sans le
//! reprendre : opacité, échelle, décalage et caractères montrés à une
//! avancée `p`, de 0 au début du geste à 1 en place. Une vignette dit ce
//! que fait le geste, elle ne le mesure pas.

use std::f32::consts::PI;

use egui::{
    Align2, CornerRadius, FontId, Rect, Response, Sense, Stroke, StrokeKind, Ui, WidgetInfo,
    WidgetType, vec2,
};
use svarog_timeline::AnimationKind;

use crate::look::ACCENT;
use crate::window::style::{BRIGHT, HOVER_EDGE, IDLE_EDGE, MUTED};

/// La taille d'une vignette, en points : cinq par rangée dans
/// l'inspecteur de largeur par défaut.
const SIZE: [f32; 2] = [46.0, 46.0];
/// La boucle du survol : le geste en 0,8 s, puis 0,4 s en place.
const LOOP: f64 = 1.2;
const PLAYED: f64 = 0.8;

/// Ce qu'un geste montre à une avancée.
#[derive(Debug, Clone, Copy, PartialEq)]
pub(super) struct Pose {
    /// L'opacité, de 0 à 1.
    pub(super) alpha: f32,
    /// Le facteur du corps.
    pub(super) scale: f32,
    /// Le décalage, en fractions du côté de la vignette.
    pub(super) shift: (f32, f32),
    /// La part des caractères montrés, de 0 à 1.
    pub(super) typed: f32,
}

/// En place, tout montré.
const SETTLED: Pose = Pose {
    alpha: 1.0,
    scale: 1.0,
    shift: (0.0, 0.0),
    typed: 1.0,
};

/// La pose de l'entrée `kind` à l'avancée `p`, bornée à `[0, 1]`.
pub(super) fn pose(kind: Option<AnimationKind>, p: f32) -> Pose {
    let p = p.clamp(0.0, 1.0);
    let away = 1.0 - (1.0 - (1.0 - p).powi(3));
    let slide = |x: f32, y: f32| Pose {
        alpha: p,
        shift: (-x * away / 3.0, -y * away / 3.0),
        ..SETTLED
    };
    match kind {
        None => SETTLED,
        Some(AnimationKind::Fade) => Pose {
            alpha: p,
            ..SETTLED
        },
        Some(AnimationKind::SlideUp) => slide(0.0, -1.0),
        Some(AnimationKind::SlideDown) => slide(0.0, 1.0),
        Some(AnimationKind::SlideLeft) => slide(-1.0, 0.0),
        Some(AnimationKind::SlideRight) => slide(1.0, 0.0),
        Some(AnimationKind::Zoom) => Pose {
            alpha: p,
            scale: 0.5 + 0.5 * p,
            ..SETTLED
        },
        Some(AnimationKind::Pop) => Pose {
            scale: 1.25 - 0.25 * p,
            ..SETTLED
        },
        Some(AnimationKind::Bounce) => Pose {
            shift: (0.0, -(1.0 - p).powi(2) * (3.0 * PI * p).cos().abs() / 3.0),
            ..SETTLED
        },
        Some(AnimationKind::Typewriter) => Pose {
            typed: p,
            ..SETTLED
        },
    }
}

/// Le nom d'un geste, tel que la carte l'écrit.
pub(super) const fn name(kind: Option<AnimationKind>) -> &'static str {
    match kind {
        None => "Aucun",
        Some(AnimationKind::Fade) => "Fondu",
        Some(AnimationKind::SlideUp) => "Monter",
        Some(AnimationKind::SlideDown) => "Descendre",
        Some(AnimationKind::SlideLeft) => "Gauche",
        Some(AnimationKind::SlideRight) => "Droite",
        Some(AnimationKind::Zoom) => "Zoom",
        Some(AnimationKind::Pop) => "Pop",
        Some(AnimationKind::Bounce) => "Rebond",
        Some(AnimationKind::Typewriter) => "Machine",
    }
}

/// La vignette de `kind`, nommée `label` pour l'accessibilité, cerclée
/// d'accent si `chosen`.
pub(super) fn show(
    ui: &mut Ui,
    kind: Option<AnimationKind>,
    label: &str,
    chosen: bool,
) -> Response {
    let (rect, response) = ui.allocate_exact_size(vec2(SIZE[0], SIZE[1]), Sense::click());
    let enabled = ui.is_enabled();
    response.widget_info(|| WidgetInfo::selected(WidgetType::Button, enabled, chosen, label));
    let hovered = response.hovered() && enabled;
    let edge = match (chosen, hovered) {
        (true, _) => Stroke::new(1.5, ACCENT),
        (false, true) => Stroke::new(1.0, HOVER_EDGE),
        (false, false) => Stroke::new(1.0, IDLE_EDGE),
    };
    let painter = ui.painter_at(rect);
    let fill = ui.visuals().extreme_bg_color;
    painter.rect(rect, CornerRadius::same(4), fill, edge, StrokeKind::Inside);
    let p = if hovered {
        ui.ctx().request_repaint();
        let time = ui.input(|input| input.time) % LOOP;
        #[expect(clippy::cast_possible_truncation, reason = "une avancée affichée")]
        let p = (time / PLAYED) as f32;
        p
    } else {
        1.0
    };
    let pose = pose(kind, p);
    let stage = Rect::from_min_max(rect.min, rect.max - vec2(0.0, 13.0));
    let at = stage.center() + vec2(pose.shift.0, pose.shift.1) * stage.height();
    let glyphs = typed("Aa", pose.typed);
    let ink = BRIGHT.gamma_multiply(pose.alpha);
    let body = FontId::proportional(17.0 * pose.scale);
    painter.text(at, Align2::CENTER_CENTER, glyphs, body, ink);
    let caption = if hovered || chosen { ACCENT } else { MUTED };
    let under = rect.center_bottom() - vec2(0.0, 7.0);
    painter.text(
        under,
        Align2::CENTER_CENTER,
        name(kind),
        FontId::proportional(9.5),
        caption,
    );
    response.on_hover_text(format!("{label} — joué au survol"))
}

/// Le début de `text` dont la part `share` des caractères est montrée.
fn typed(text: &str, share: f32) -> String {
    let count = text.chars().count();
    #[expect(
        clippy::cast_possible_truncation,
        clippy::cast_sign_loss,
        clippy::cast_precision_loss,
        reason = "quelques caractères, une part bornée à [0, 1]"
    )]
    let shown = (count as f32 * share.clamp(0.0, 1.0)).ceil() as usize;
    text.chars().take(shown).collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn at_rest_every_move_is_in_place() {
        for kind in [
            AnimationKind::Fade,
            AnimationKind::Pop,
            AnimationKind::SlideUp,
        ] {
            assert_eq!(pose(Some(kind), 1.0), SETTLED, "{kind:?}");
        }
    }

    #[test]
    fn a_fade_starts_invisible() {
        assert!(pose(Some(AnimationKind::Fade), 0.0).alpha.abs() < 1e-6);
    }

    #[test]
    fn a_pop_starts_a_quarter_larger() {
        assert!((pose(Some(AnimationKind::Pop), 0.0).scale - 1.25).abs() < 1e-6);
    }

    #[test]
    fn a_slide_up_starts_below() {
        assert!(pose(Some(AnimationKind::SlideUp), 0.0).shift.1 > 0.0);
    }

    #[test]
    fn a_typewriter_shows_its_first_letter_halfway() {
        let half = pose(Some(AnimationKind::Typewriter), 0.5);
        assert_eq!(typed("Aa", half.typed), "A");
    }
}
