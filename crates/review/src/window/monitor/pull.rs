//! Ce qu'un glissé sur le cadre fait de la transformation d'un clip
//! (SV-402), en pixels du cadre du projet : l'intérieur déplace, un coin
//! met à l'échelle autour du centre, la poignée du dessus tourne autour
//! du centre. Maj contraint le déplacement à un axe et la rotation à des
//! pas de 15°.
//!
//! **Le pointeur est flottant, la transformation entière** : chaque
//! membre est arrondi puis borné comme un réglage de l'inspecteur
//! (`inspector/dial.rs`), et seule la valeur entière part au serveur.
//!
//! **L'échelle suit l'éloignement du centre** : un coin mené deux fois
//! plus loin du centre double l'échelle, quel que soit le coin, et le
//! clip garde son rapport — le geste proportionnel de `CapCut`.

use egui::{Pos2, Vec2};
use svarog_timeline::Pose;

use super::super::inspector::{clamped, rounded};
use super::outline::Grab;

/// Le pas de la rotation contrainte, en degrés.
const STEP: f32 = 15.0;

/// Un glissé pris sur le cadre : ce qu'il tient, la transformation de son
/// départ, et, en pixels du cadre, le point pris et le centre du clip.
#[derive(Debug, Clone, Copy, PartialEq)]
pub(super) struct Pull {
    pub(super) grab: Grab,
    pub(super) from: Pose,
    pub(super) start: Pos2,
    pub(super) center: Pos2,
}

impl Pull {
    /// La transformation que le pointeur en `at`, en pixels du cadre,
    /// demande ; contrainte si `shift`.
    pub(super) fn to(&self, at: Pos2, shift: bool) -> Pose {
        let mut wanted = self.from;
        match self.grab {
            Grab::Body => {
                let moved = constrained(at - self.start, shift);
                wanted.x = clamped(self.from.x.value() + rounded(moved.x));
                wanted.y = clamped(self.from.y.value() + rounded(moved.y));
            }
            Grab::Corner(_) => {
                let reach = (self.start - self.center).length();
                let ratio = if reach < 1.0 {
                    1.0
                } else {
                    (at - self.center).length() / reach
                };
                wanted.scale = clamped(rounded(level(self.from.scale.value()) * ratio));
            }
            Grab::Turn => wanted.rotation = clamped(self.turned(at, shift)),
        }
        wanted
    }

    /// La rotation que le pointeur en `at` demande, en degrés entiers,
    /// ramenée dans [−360, 360].
    fn turned(&self, at: Pos2, shift: bool) -> i32 {
        let bearing = |point: Pos2| {
            let toward = point - self.center;
            toward.y.atan2(toward.x).to_degrees()
        };
        let mut delta = bearing(at) - bearing(self.start);
        if delta > 180.0 {
            delta -= 360.0;
        } else if delta <= -180.0 {
            delta += 360.0;
        }
        let mut degrees = level(self.from.rotation.value()) + delta;
        if shift {
            degrees = (degrees / STEP).round() * STEP;
        }
        let whole = rounded(degrees);
        match whole {
            361.. => whole - 360,
            ..=-361 => whole + 360,
            _ => whole,
        }
    }
}

/// `moved`, réduit à son axe le plus long si `shift`.
fn constrained(moved: Vec2, shift: bool) -> Vec2 {
    match (shift, moved.x.abs() >= moved.y.abs()) {
        (false, _) => moved,
        (true, true) => Vec2::new(moved.x, 0.0),
        (true, false) => Vec2::new(0.0, moved.y),
    }
}

/// Un membre de transformation, en flottant pour le calcul du geste.
#[expect(
    clippy::cast_precision_loss,
    reason = "les membres tiennent dans ±16 384, exacts en f32"
)]
fn level(value: i32) -> f32 {
    value as f32
}

#[cfg(test)]
mod tests {
    use egui::pos2;
    use svarog_timeline::Level;

    use super::*;

    /// Un glissé de `grab` pris en `start`, le clip neutre centré sur
    /// (960, 540).
    fn pull(grab: Grab, start: Pos2) -> Pull {
        Pull {
            grab,
            from: Pose::IDENTITY,
            start,
            center: pos2(960.0, 540.0),
        }
    }

    #[test]
    fn dragging_the_body_moves_the_clip_by_the_rounded_offset() {
        let wanted = pull(Grab::Body, pos2(500.0, 500.0)).to(pos2(620.4, 449.6), false);
        assert_eq!((wanted.x.value(), wanted.y.value()), (120, -50));
    }

    #[test]
    fn shift_keeps_a_move_on_its_longer_axis() {
        let wanted = pull(Grab::Body, pos2(500.0, 500.0)).to(pos2(620.0, 450.0), true);
        assert_eq!((wanted.x.value(), wanted.y.value()), (120, 0));
    }

    #[test]
    fn a_corner_led_half_as_far_from_the_centre_halves_the_scale() {
        let wanted = pull(Grab::Corner(2), pos2(1920.0, 1080.0)).to(pos2(1440.0, 810.0), false);
        assert_eq!(wanted.scale.value(), 50);
    }

    #[test]
    fn a_corner_led_past_the_bound_stops_at_the_largest_scale() {
        let wanted = pull(Grab::Corner(0), pos2(959.0, 540.0)).to(pos2(0.0, 540.0), false);
        assert_eq!(wanted.scale.value(), 1000);
    }

    #[test]
    fn the_knob_led_from_above_to_the_right_turns_a_quarter_clockwise() {
        let wanted = pull(Grab::Turn, pos2(960.0, 0.0)).to(pos2(1500.0, 540.0), false);
        assert_eq!(wanted.rotation.value(), 90);
    }

    #[test]
    fn shift_turns_by_steps_of_fifteen_degrees() {
        // atan(200 / 500) ≈ 21,8° depuis la verticale : le pas le plus proche est 15°.
        let wanted = pull(Grab::Turn, pos2(960.0, 40.0)).to(pos2(1160.0, 40.0), true);
        assert_eq!(wanted.rotation.value(), 15);
    }

    #[test]
    fn a_turn_past_a_full_circle_wraps_back_inside_the_bounds() -> Result<(), String> {
        let mut grabbed = pull(Grab::Turn, pos2(960.0, 0.0));
        grabbed.from.rotation = Level::new(350).map_err(|e| e.to_string())?;
        let wanted = grabbed.to(pos2(1500.0, 540.0), false);
        assert_eq!(wanted.rotation.value(), 80);
        Ok(())
    }
}
