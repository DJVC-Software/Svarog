//! Le cadre du projet posé dans le moniteur (SV-402) : où tombe, à
//! l'écran, un pixel du cadre de la timeline, et l'inverse.
//!
//! **Le rapport est celui du projet, non celui de l'image reçue** : les
//! poignées se dessinent dès qu'un clip est choisi, avant toute image, et
//! l'image que `preview` rend garde le rapport du projet à l'arrondi de
//! ses dimensions près, moins d'un point.
//!
//! **Une échelle et une translation, aucune rotation** : un rectangle
//! tourné du cadre reste un rectangle tourné du même angle à l'écran.

use egui::{Pos2, Rect, Vec2, vec2};

use crate::domain::{Resolution, Shot};

/// Le cadre du projet, de `width` sur `height` pixels, posé sur `rect` à
/// l'écran.
#[derive(Debug, Clone, Copy, PartialEq)]
pub(super) struct Stage {
    pub(super) rect: Rect,
    /// Le cadre, en pixels.
    size: Vec2,
}

impl Stage {
    /// Le cadre de `resolution`, le plus grand qui tienne centré dans
    /// `room` à son rapport : bandes noires en haut et en bas, ou sur les
    /// côtés.
    #[expect(
        clippy::cast_precision_loss,
        reason = "des dimensions de cadre, loin des 2^24 pixels où un f32 perd l'unité"
    )]
    pub(super) fn fitted(room: Rect, resolution: Resolution) -> Self {
        let (width, height) = (resolution.width as f32, resolution.height.max(1) as f32);
        let ratio = width / height;
        let shown = room.width().min(room.height() * ratio);
        let rect = Rect::from_center_size(room.center(), vec2(shown, shown / ratio));
        Self {
            rect,
            size: vec2(width.max(1.0), height),
        }
    }

    /// Combien de points de l'écran fait un pixel du cadre.
    pub(super) fn zoom(&self) -> f32 {
        self.rect.width() / self.size.x
    }

    /// Le cadre, en pixels (SV-426).
    pub(super) const fn extent(&self) -> Vec2 {
        self.size
    }

    /// Le centre du cadre, en pixels.
    pub(super) fn middle(&self) -> Pos2 {
        Pos2::ZERO + self.size / 2.0
    }

    /// Le point de l'écran du pixel `pixel` du cadre.
    pub(super) fn screen_of(&self, pixel: Pos2) -> Pos2 {
        self.rect.min + pixel.to_vec2() * self.zoom()
    }

    /// Le pixel du cadre sous le point `point` de l'écran.
    pub(super) fn pixel_of(&self, point: Pos2) -> Pos2 {
        Pos2::ZERO + (point - self.rect.min) / self.zoom()
    }
}

/// Le plus grand rectangle de `room`, centré, au rapport de `shot`.
#[expect(
    clippy::cast_precision_loss,
    reason = "des dimensions d'image, loin des 2^24 pixels où un f32 perd l'unité"
)]
pub(super) fn fit(room: Rect, shot: &Shot) -> Rect {
    let ratio = shot.width as f32 / shot.height.max(1) as f32;
    let width = room.width().min(room.height() * ratio);
    let size = vec2(width, width / ratio);
    Rect::from_center_size(room.center(), size)
}

#[cfg(test)]
mod tests {
    use egui::pos2;

    use super::*;

    const FULL_HD: Resolution = Resolution {
        width: 1920,
        height: 1080,
    };

    #[test]
    fn a_wide_frame_in_a_tall_room_gets_bands_above_and_below() {
        let room = Rect::from_min_size(pos2(100.0, 0.0), vec2(960.0, 940.0));
        let stage = Stage::fitted(room, FULL_HD);
        assert_eq!(
            stage.rect,
            Rect::from_min_size(pos2(100.0, 200.0), vec2(960.0, 540.0))
        );
    }

    #[test]
    fn a_wide_frame_in_a_wider_room_gets_bands_on_the_sides() {
        let room = Rect::from_min_size(pos2(0.0, 50.0), vec2(1_160.0, 540.0));
        let stage = Stage::fitted(room, FULL_HD);
        assert_eq!(
            stage.rect,
            Rect::from_min_size(pos2(100.0, 50.0), vec2(960.0, 540.0))
        );
    }

    #[test]
    fn a_frame_pixel_goes_to_the_screen_and_back_exactly() {
        let room = Rect::from_min_size(pos2(100.0, 200.0), vec2(960.0, 540.0));
        let stage = Stage::fitted(room, FULL_HD);
        let pixel = pos2(480.0, 270.0);
        let point = stage.screen_of(pixel);
        assert_eq!(point, pos2(340.0, 335.0));
        assert_eq!(stage.pixel_of(point), pixel);
    }

    #[test]
    fn the_middle_of_a_full_hd_frame_is_its_centre_pixel() {
        let room = Rect::from_min_size(Pos2::ZERO, vec2(960.0, 540.0));
        assert_eq!(Stage::fitted(room, FULL_HD).middle(), pos2(960.0, 540.0));
    }
}
