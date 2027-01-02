//! L'image d'une transition d'extension dans sa vignette (SV-552) : la
//! forme du cœur qu'elle rappelle, ou un coin qui gagne l'image.
//!
//! **Lue de la forme d'`xfade` que le manifeste nomme**, et non de son
//! titre : c'est ce que le rendu dessine. Le sens est mesuré sur l'image
//! (`render/tests/transitions/package.rs`) : `diagtl` fait entrer le plan
//! par le coin bas-droit, `smoothleft` par la droite, comme `wipeleft`
//! (`render/compile/fade/xfade.rs`). Une forme sans parente proche (les
//! fondus rapide, lent, gris, par distance) se montre en fondu enchaîné.

use egui::{Painter, Pos2, Rect, Shape, Stroke, Vec2, vec2};
use svarog_timeline::TransitionKind;

use super::thumb::{Letter, plan};
use crate::look::ACCENT_DEEP;

/// Ce que la vignette dessine.
#[derive(Debug, Clone, PartialEq)]
pub(super) enum Look {
    /// Une forme du cœur.
    Core(TransitionKind),
    /// L'entrant gagne l'image depuis le coin `0`, par une frontière en
    /// diagonale ; le coin en unités de l'image, `(-1, -1)` en haut à
    /// gauche.
    Diagonal(Vec2),
    /// L'entrant gagne l'image depuis le coin `0`, en rectangle.
    Corner(Vec2),
}

/// L'image de la forme d'`xfade` `xfade`.
pub(super) fn look(xfade: &str) -> Look {
    use TransitionKind as K;
    let (tl, tr, bl, br) = (
        vec2(-1.0, -1.0),
        vec2(1.0, -1.0),
        vec2(-1.0, 1.0),
        vec2(1.0, 1.0),
    );
    Look::Core(match xfade {
        "diagtl" => return Look::Diagonal(br),
        "diagtr" => return Look::Diagonal(bl),
        "diagbl" => return Look::Diagonal(tr),
        "diagbr" => return Look::Diagonal(tl),
        "wipetl" => return Look::Corner(br),
        "wipetr" => return Look::Corner(bl),
        "wipebl" => return Look::Corner(tr),
        "wipebr" => return Look::Corner(tl),
        "smoothleft" | "hlslice" | "hlwind" | "revealleft" => K::WipeFromRight,
        "smoothright" | "hrslice" | "hrwind" | "revealright" => K::WipeFromLeft,
        "smoothup" | "vuslice" | "vuwind" | "revealup" => K::WipeFromBottom,
        "smoothdown" | "vdslice" | "vdwind" | "revealdown" => K::WipeFromTop,
        "circlecrop" | "rectcrop" => K::DipToBlack,
        "vertclose" | "squeezev" => K::CurtainVertical,
        "horzclose" | "squeezeh" => K::CurtainHorizontal,
        "radial" => K::CircleOpen,
        _ => K::CrossFade,
    })
}

/// Le coin `corner` gagné jusqu'à `p` : en diagonale si `diagonal`, en
/// rectangle sinon.
pub(super) fn corner(
    painter: &Painter,
    screen: Rect,
    (corner, diagonal): (Vec2, bool),
    p: f32,
) -> Vec<Letter> {
    plan(painter, screen, false, 1.0);
    let at = |u: f32, v: f32| -> Pos2 {
        let x = if corner.x < 0.0 { u } else { 1.0 - u };
        let y = if corner.y < 0.0 { v } else { 1.0 - v };
        screen.min + vec2(x * screen.width(), y * screen.height())
    };
    if !diagonal {
        let won = Rect::from_two_pos(at(0.0, 0.0), at(p, p));
        painter.rect_filled(won, 0.0, ACCENT_DEEP);
        return vec![(won, true)];
    }
    let reach = 2.0 * p;
    let points = if reach <= 1.0 {
        vec![at(0.0, 0.0), at(reach, 0.0), at(0.0, reach)]
    } else {
        let edge = reach - 1.0;
        vec![
            at(0.0, 0.0),
            at(1.0, 0.0),
            at(1.0, edge),
            at(edge, 1.0),
            at(0.0, 1.0),
        ]
    };
    painter.add(Shape::convex_polygon(points, ACCENT_DEEP, Stroke::NONE));
    vec![(screen, p >= 0.5)]
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_diagonal_enters_by_the_corner_the_render_shows() {
        // Mesuré : à mi-transition, `diagbr` a passé le coin haut-gauche.
        assert_eq!(look("diagbr"), Look::Diagonal(vec2(-1.0, -1.0)));
        assert_eq!(
            look("smoothleft"),
            Look::Core(TransitionKind::WipeFromRight)
        );
        assert_eq!(look("fadeslow"), Look::Core(TransitionKind::CrossFade));
    }
}
