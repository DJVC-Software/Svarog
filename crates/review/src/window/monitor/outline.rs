//! Le cadre d'un clip transformé, à l'écran, et ses poignées (SV-402) :
//! le rectangle de son image ramenée au cadre du projet, mise à l'échelle
//! et tournée autour de son centre, décalé comme le rendu le pose
//! (`render/compile/image.rs`).
//!
//! **Le recadrage ne change pas le cadre** : il rend des bords
//! transparents sans déplacer l'image, comme le rendu ; le cadre reste
//! celui de l'image entière, comme dans Premiere.
//!
//! **L'angle se compte dans le sens horaire** : l'écran a ses `y` vers le
//! bas, et la rotation usuelle d'un vecteur y tourne dans le sens horaire,
//! celui de `rotate` de ffmpeg.

use egui::{Pos2, Vec2, vec2};
use svarog_timeline::Pose;

use super::stage::Stage;

/// La distance, en points, entre le haut du cadre et la poignée de
/// rotation.
const STEM: f32 = 26.0;
/// Le rayon, en points, où le pointeur prend une poignée.
pub(super) const REACH: f32 = 8.0;

/// Ce que le pointeur prend du cadre.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum Grab {
    /// L'intérieur : le clip se déplace.
    Body,
    /// Un coin, de rang 0 en haut à gauche, puis dans le sens horaire :
    /// le clip se met à l'échelle.
    Corner(usize),
    /// La poignée au-dessus du cadre : le clip tourne.
    Turn,
}

/// Le cadre d'un clip à l'écran : son centre, sa demi-taille et son angle
/// en radians.
#[derive(Debug, Clone, Copy, PartialEq)]
pub(super) struct Outline {
    center: Pos2,
    half: Vec2,
    angle: f32,
}

impl Outline {
    /// Le cadre de l'image transformée par `transform`, posé par `stage`.
    pub(super) fn of(transform: Pose, stage: &Stage) -> Self {
        let offset = vec2(level(transform.x.value()), level(transform.y.value()));
        let scale = level(transform.scale.value()) / 100.0;
        let half = stage.middle().to_vec2() * scale * stage.zoom();
        Self {
            center: stage.screen_of(stage.middle() + offset),
            half,
            angle: level(transform.rotation.value()).to_radians(),
        }
    }

    /// Le centre du cadre.
    pub(super) const fn center(&self) -> Pos2 {
        self.center
    }

    /// Les quatre coins, du haut à gauche dans le sens horaire.
    pub(super) fn corners(&self) -> [Pos2; 4] {
        [(-1.0, -1.0), (1.0, -1.0), (1.0, 1.0), (-1.0, 1.0)]
            .map(|(x, y)| self.center + self.turned(vec2(x * self.half.x, y * self.half.y)))
    }

    /// Le milieu du haut du cadre, et la poignée de rotation au-dessus.
    pub(super) fn stem(&self) -> [Pos2; 2] {
        let top = self.center + self.turned(vec2(0.0, -self.half.y));
        [top, top + self.turned(vec2(0.0, -STEM))]
    }

    /// Ce que le pointeur prend en `at` : la poignée de rotation d'abord,
    /// puis un coin, puis l'intérieur ; `None` hors du cadre.
    pub(super) fn grab(&self, at: Pos2) -> Option<Grab> {
        let near = |handle: Pos2| handle.distance(at) <= REACH;
        if near(self.stem()[1]) {
            return Some(Grab::Turn);
        }
        if let Some(rank) = self.corners().into_iter().position(near) {
            return Some(Grab::Corner(rank));
        }
        let local = rotated(at - self.center, -self.angle);
        let inside = local.x.abs() <= self.half.x && local.y.abs() <= self.half.y;
        inside.then_some(Grab::Body)
    }

    /// `vector` tourné de l'angle du cadre.
    /// Le point de l'écran à `share` centièmes de la largeur et de la
    /// hauteur de l'image du clip, depuis son coin haut gauche : où le
    /// masque se place (SV-447).
    pub(super) fn at_share(&self, share: Vec2) -> Pos2 {
        let local = vec2(
            (share.x / 50.0 - 1.0) * self.half.x,
            (share.y / 50.0 - 1.0) * self.half.y,
        );
        self.center + self.turned(local)
    }

    /// Les centièmes de l'image du clip sous le point `at` de l'écran.
    pub(super) fn share_of(&self, at: Pos2) -> Vec2 {
        let local = rotated(at - self.center, -self.angle);
        let half = self.half.max(vec2(f32::EPSILON, f32::EPSILON));
        vec2(
            (local.x / half.x + 1.0) * 50.0,
            (local.y / half.y + 1.0) * 50.0,
        )
    }

    fn turned(&self, vector: Vec2) -> Vec2 {
        rotated(vector, self.angle)
    }
}

/// `vector` tourné de `angle` radians, dans le sens horaire de l'écran.
fn rotated(vector: Vec2, angle: f32) -> Vec2 {
    let (sin, cos) = angle.sin_cos();
    vec2(
        vector.x * cos - vector.y * sin,
        vector.x * sin + vector.y * cos,
    )
}

/// Un membre de transformation, pour l'affichage.
#[expect(
    clippy::cast_precision_loss,
    reason = "les membres tiennent dans ±16 384, exacts en f32"
)]
fn level(value: i32) -> f32 {
    value as f32
}

#[cfg(test)]
mod tests {
    use egui::{Rect, pos2};
    use svarog_timeline::Level;

    use super::*;
    use crate::domain::Resolution;

    /// Un cadre 1920 × 1080 montré à moitié, de (0, 0) à (960, 540).
    fn stage() -> Stage {
        let room = Rect::from_min_size(Pos2::ZERO, vec2(960.0, 540.0));
        Stage::fitted(
            room,
            Resolution {
                width: 1920,
                height: 1080,
            },
        )
    }

    fn close(a: Pos2, b: Pos2) -> bool {
        a.distance(b) < 1e-3
    }

    #[test]
    fn a_neutral_clip_outlines_the_whole_frame() {
        let corners = Outline::of(Pose::IDENTITY, &stage()).corners();
        assert_eq!(corners[0], pos2(0.0, 0.0));
        assert_eq!(corners[2], pos2(960.0, 540.0));
    }

    #[test]
    fn a_half_size_clip_moved_right_outlines_a_smaller_box_off_centre() -> Result<(), String> {
        let mut transform = Pose::IDENTITY;
        transform.scale = Level::new(50).map_err(|e| e.to_string())?;
        transform.x = Level::new(480).map_err(|e| e.to_string())?;
        let corners = Outline::of(transform, &stage()).corners();
        assert_eq!(corners[0], pos2(480.0, 135.0));
        assert_eq!(corners[2], pos2(960.0, 405.0));
        Ok(())
    }

    #[test]
    fn a_quarter_turn_lays_the_top_edge_on_the_right() -> Result<(), String> {
        let mut transform = Pose::IDENTITY;
        transform.rotation = Level::new(90).map_err(|e| e.to_string())?;
        let [top, knob] = Outline::of(transform, &stage()).stem();
        assert!(close(top, pos2(480.0 + 270.0, 270.0)), "{top:?}");
        assert!(close(knob, pos2(480.0 + 270.0 + STEM, 270.0)), "{knob:?}");
        Ok(())
    }

    #[test]
    fn the_pointer_takes_the_knob_then_a_corner_then_the_body() {
        let outline = Outline::of(Pose::IDENTITY, &stage());
        assert_eq!(outline.grab(pos2(480.0, -STEM)), Some(Grab::Turn));
        assert_eq!(outline.grab(pos2(957.0, 3.0)), Some(Grab::Corner(1)));
        assert_eq!(outline.grab(pos2(300.0, 200.0)), Some(Grab::Body));
        assert_eq!(outline.grab(pos2(980.0, 200.0)), None);
    }
}
