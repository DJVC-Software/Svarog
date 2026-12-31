//! Les images clés d'un clip sur son pavé de la timeline (SV-422) : un
//! petit losange au bas du pavé, à chaque instant où un membre de sa
//! transformation en porte une, comme Premiere ou `CapCut` les marquent.
//!
//! **Un losange par instant**, quel que soit le nombre de membres qui y
//! ont une image clé : la timeline dit où l'image change de cap, la carte
//! Transformation de l'inspecteur dit quoi. Les instants hors du clip — une
//! image clé qu'un rognage de la tête a laissée avant son début — ne se
//! dessinent pas ; une image clé au bord du clip se pose juste en dedans.

use egui::{Color32, Painter, Pos2, Rect, Shape, Stroke, pos2, vec2};

use super::timeline::Canvas;
use crate::domain::Block;

/// Le demi-côté d'un losange, en points.
const HALF: f32 = 4.0;
/// Le fond d'un losange : clair, lisible sur une bande d'images.
const FILL: Color32 = Color32::from_rgb(236, 236, 236);
/// Son bord, sombre, qui le détache d'un ciel clair.
const RIM: Color32 = Color32::from_black_alpha(200);

/// Les losanges des images clés de `block` sur son pavé `rect`.
pub(super) fn show(painter: &Painter, canvas: &Canvas, block: &Block, rect: Rect) {
    let Some(transform) = &block.transform else {
        return;
    };
    let y = rect.bottom() - HALF - 3.0;
    for offset in transform.key_instants() {
        let Ok(at) = block.span.start().checked_add(offset) else {
            continue;
        };
        if at < block.span.start() || at > block.span.end() {
            continue;
        }
        // Une image clé au bord du clip y reste entière, sur son bord.
        let inner = (rect.left() + HALF + 2.0, rect.right() - HALF - 2.0);
        let x = canvas.x(at).max(inner.0).min(inner.1);
        diamond(painter, pos2(x, y));
    }
}

/// Un losange plein centré sur `center`.
fn diamond(painter: &Painter, center: Pos2) {
    let points = vec![
        center - vec2(0.0, HALF),
        center + vec2(HALF, 0.0),
        center + vec2(0.0, HALF),
        center - vec2(HALF, 0.0),
    ];
    painter.add(Shape::convex_polygon(points, FILL, Stroke::new(1.0, RIM)));
}
