//! Le bloc d'un texte dans le cadre du projet (SV-426), en pixels : ce que
//! le moniteur dessine autour d'un texte choisi, et les repères qui
//! l'aimantent pendant son déplacement.
//!
//! **Le bloc est estimé** : la fenêtre ne mesure pas les glyphes que
//! `drawtext` dessinera. Une capitale fait environ 0,6 du corps, une ligne
//! 1,2 ; le bloc d'un texte de la fenêtre est ainsi au plus à quelques
//! pixels de l'image rendue, ce que le cadre montre et que la position
//! écrite n'utilise pas : seule son ancre part.
//!
//! **Les repères** sont le milieu du cadre, dans les deux sens, et les
//! marges sûres, à 5 % de chaque bord : le bloc qui s'en approche de moins
//! de `PULL` pixels de l'écran s'y colle.

use egui::{Pos2, Rect, Vec2, vec2};
use svarog_timeline::Anchor;

/// L'avance d'un caractère, en fraction du corps.
const ADVANCE: f32 = 0.6;
/// La hauteur d'une ligne, en fraction du corps.
const LINE: f32 = 1.2;
/// La marge sûre, en fraction du cadre.
const SAFE: f32 = 0.05;

/// Un repère du cadre, en pixels : une verticale en `x`, une horizontale
/// en `y`.
#[derive(Debug, Clone, Copy, PartialEq)]
pub(super) enum Guide {
    Vertical(f32),
    Horizontal(f32),
}

/// Le point du bloc que l'ancre désigne, en fraction de sa largeur et de
/// sa hauteur.
pub(super) const fn anchor_point(anchor: Anchor) -> Vec2 {
    let x = match anchor {
        Anchor::TopLeft | Anchor::CenterLeft | Anchor::BottomLeft => 0.0,
        Anchor::TopCenter | Anchor::Center | Anchor::BottomCenter => 0.5,
        Anchor::TopRight | Anchor::CenterRight | Anchor::BottomRight => 1.0,
    };
    let y = match anchor {
        Anchor::TopLeft | Anchor::TopCenter | Anchor::TopRight => 0.0,
        Anchor::CenterLeft | Anchor::Center | Anchor::CenterRight => 0.5,
        Anchor::BottomLeft | Anchor::BottomCenter | Anchor::BottomRight => 1.0,
    };
    vec2(x, y)
}

/// Le bloc de `content` au corps `size`, son point `anchor` posé en `at`.
#[expect(
    clippy::cast_precision_loss,
    reason = "un compte de caractères et de lignes, loin des 2^24 où un f32 perd l'unité"
)]
pub(super) fn block(content: &str, size: u16, (anchor, at): (Anchor, Pos2)) -> Rect {
    let lines = content.lines().count().max(1);
    let widest = content
        .lines()
        .map(|line| line.chars().count())
        .max()
        .unwrap_or(0);
    let body = f32::from(size);
    let extent = vec2(
        widest.max(1) as f32 * body * ADVANCE,
        lines as f32 * body * LINE,
    );
    let corner = at - anchor_point(anchor) * extent;
    Rect::from_min_size(corner, extent)
}

/// `rect` collé aux repères du cadre `frame` dont il passe à moins de
/// `pull` pixels, et les repères qui le tiennent.
pub(super) fn snapped(rect: Rect, frame: Vec2, pull: f32) -> (Rect, Vec<Guide>) {
    let (dx, vertical) = nearest(
        [rect.left(), rect.center().x, rect.right()],
        [frame.x * SAFE, frame.x / 2.0, frame.x * (1.0 - SAFE)],
        pull,
    );
    let (dy, horizontal) = nearest(
        [rect.top(), rect.center().y, rect.bottom()],
        [frame.y * SAFE, frame.y / 2.0, frame.y * (1.0 - SAFE)],
        pull,
    );
    let mut guides = Vec::new();
    guides.extend(vertical.map(Guide::Vertical));
    guides.extend(horizontal.map(Guide::Horizontal));
    (rect.translate(vec2(dx, dy)), guides)
}

/// Le plus petit écart de moins de `pull` entre l'un des `edges` et l'un
/// des `lines`, et la ligne atteinte ; aucun écart sinon.
fn nearest(edges: [f32; 3], lines: [f32; 3], pull: f32) -> (f32, Option<f32>) {
    let mut best: Option<(f32, f32)> = None;
    for edge in edges {
        for line in lines {
            let gap = line - edge;
            if gap.abs() < pull && best.is_none_or(|(kept, _)| gap.abs() < kept.abs()) {
                best = Some((gap, line));
            }
        }
    }
    best.map_or((0.0, None), |(gap, line)| (gap, Some(line)))
}

/// Le point d'ancre de `rect`.
pub(super) fn anchored(rect: Rect, anchor: Anchor) -> Pos2 {
    rect.min + anchor_point(anchor) * rect.size()
}

#[cfg(test)]
mod tests {
    use egui::pos2;

    use super::*;

    const FRAME: Vec2 = vec2(1920.0, 1080.0);

    #[test]
    fn a_centred_block_sits_around_its_anchor() {
        let rect = block("Bonjour", 100, (Anchor::Center, pos2(960.0, 540.0)));
        // Sept caractères de 60 px, une ligne de 120 px.
        assert_eq!(
            rect,
            Rect::from_center_size(pos2(960.0, 540.0), vec2(420.0, 120.0))
        );
    }

    #[test]
    fn a_bottom_left_anchor_puts_the_block_above_and_to_the_right() {
        let rect = block("Ab\nC", 50, (Anchor::BottomLeft, pos2(100.0, 900.0)));
        assert_eq!(
            rect,
            Rect::from_min_max(pos2(100.0, 780.0), pos2(160.0, 900.0))
        );
    }

    #[test]
    fn a_block_close_to_the_middle_snaps_to_it_and_shows_the_guide() {
        let rect = Rect::from_center_size(pos2(965.0, 300.0), vec2(200.0, 100.0));
        let (snapped, guides) = snapped(rect, FRAME, 8.0);
        assert_eq!(snapped.center(), pos2(960.0, 300.0));
        assert_eq!(guides, [Guide::Vertical(960.0)]);
    }

    #[test]
    fn a_block_close_to_the_safe_margin_snaps_its_edge_to_it() {
        let rect = Rect::from_min_size(pos2(400.0, 1000.0), vec2(200.0, 30.0));
        let (snapped, guides) = snapped(rect, FRAME, 8.0);
        assert_eq!(snapped.max, pos2(600.0, 1026.0));
        assert_eq!(guides, [Guide::Horizontal(1026.0)]);
    }

    #[test]
    fn a_block_far_from_any_guide_stays_where_it_is() {
        let rect = Rect::from_min_size(pos2(300.0, 300.0), vec2(100.0, 50.0));
        assert_eq!(snapped(rect, FRAME, 8.0), (rect, Vec::new()));
    }
}
