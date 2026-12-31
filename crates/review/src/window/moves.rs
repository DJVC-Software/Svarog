//! Les mouvements de caméra d'un clip marqués sur son pavé (SV-431) : un
//! losange par punch, une bande qui s'amincit par tremblement, un point
//! par battement de la pulsation, en bas du pavé pour laisser les images
//! lisibles.
//!
//! Les instants sont ceux de la piste : seuls ceux qui tombent sur le pavé
//! se dessinent.

use egui::{Color32, Rect, Shape, Stroke, Ui, pos2, vec2};
use svarog_timeline::Timecode;

use super::preview::Strip;
use crate::domain::Block;

/// La teinte des marques : un corail, distinct de l'ambre des temps forts
/// et du rouge de la tête de lecture.
const MARK: Color32 = Color32::from_rgb(255, 140, 110);
/// Le demi-côté d'un losange de punch.
const DIAMOND: f32 = 4.0;
/// La hauteur d'une bande de tremblement à son début.
const BAND: f32 = 6.0;

/// Les marques des mouvements de `block` sur son pavé `rect`.
pub(super) fn show(ui: &Ui, strip: &Strip<'_>, block: &Block, rect: Rect) {
    let Some(motion) = &block.motion else {
        return;
    };
    let painter = ui.painter_at(rect.intersect(strip.canvas.area));
    let on = |at: Timecode| block.span.contains(at);
    let floor = rect.bottom() - DIAMOND - 2.0;
    for punch in motion.punch.iter().filter(|punch| on(punch.at)) {
        let centre = pos2(strip.canvas.x(punch.at), floor);
        let corners = [
            vec2(0.0, -1.0),
            vec2(1.0, 0.0),
            vec2(0.0, 1.0),
            vec2(-1.0, 0.0),
        ];
        let points = corners.map(|corner| centre + corner * DIAMOND).to_vec();
        painter.add(Shape::convex_polygon(
            points,
            MARK,
            Stroke::new(1.0, Color32::BLACK),
        ));
    }
    for shake in &motion.shake {
        band(&painter, strip, (shake.at, shake.duration), rect);
    }
    let beats = motion.pulse.iter().flat_map(|pulse| pulse.at.iter());
    for at in beats.filter(|at| on(**at)) {
        painter.circle_filled(pos2(strip.canvas.x(*at), floor), 1.5, MARK);
    }
}

/// La bande d'un tremblement de `at` pendant `duration`, haute à son début
/// et nulle à sa fin, comme sa force.
fn band(
    painter: &egui::Painter,
    strip: &Strip<'_>,
    (at, duration): (Timecode, Timecode),
    rect: Rect,
) {
    let Ok(end) = at.checked_add(duration) else {
        return;
    };
    let (left, right) = (strip.canvas.x(at), strip.canvas.x(end));
    let points = vec![
        pos2(left, rect.bottom() - BAND),
        pos2(right, rect.bottom()),
        pos2(left, rect.bottom()),
    ];
    painter.add(Shape::convex_polygon(
        points,
        MARK.gamma_multiply(0.8),
        Stroke::NONE,
    ));
}
