//! La bulle d'un glissé (SV-466) : pendant qu'un clip se déplace ou se
//! rogne, une bulle près du pointeur dit où il commence et de combien il
//! a bougé, comme Premiere ou Resolve l'affichent. Sans elle, un placement
//! à l'image près se jugeait à l'œil.
//!
//! **Ce que l'aperçu montre, rien de plus** (`domain/edit.rs`) : le
//! premier clip placé, celui que la main a pris, comparé à sa place dans
//! la scène. Un rognage par la fin dit « Rogner la fin » et sa fin, un
//! rognage par le début « Rogner le début » et son début, un déplacement
//! son début ; un média porté, où il se poserait. Sur le côté d'un bord
//! commun, la bulle dit ainsi qu'on rogne un clip seul, et non la coupe.
//!
//! **Un roll, un slip ou un slide disent leur geste** (SV-482) : son nom et
//! son écart en images, et « limite » quand une source l'arrête, dès
//! l'appui et même sans écart.

use egui::{Color32, FontId, Pos2, Rect, Stroke, StrokeKind, Ui, Vec2, vec2};
use svarog_timeline::{TimeRange, Timecode};

use super::{Canvas, labeled};
use crate::domain::{Gesture, Placed, Preview, Readout, Scene};
use crate::window::grip::Hand;
use crate::window::style::{BAR, BRIGHT, EDGE};

/// La bulle de l'aperçu de `hand`, tant qu'elle tient un geste, près du
/// pointeur, dans `canvas`.
pub(super) fn show(ui: &Ui, canvas: &Canvas, scene: &Scene, hand: &Hand) {
    if !hand.holding() {
        return;
    }
    let text = match hand.readout() {
        Some(readout) => Some(told(readout)),
        None => hand.shown().and_then(|preview| said(scene, preview)),
    };
    let Some(text) = text else {
        return;
    };
    let Some(at) = ui.ctx().pointer_latest_pos() else {
        return;
    };
    let painter = ui.painter_at(canvas.whole);
    let font = FontId::monospace(12.0);
    let galley = painter.layout_no_wrap(text.clone(), font, BRIGHT);
    let size = galley.size() + vec2(16.0, 8.0);
    let corner = at + vec2(12.0, -size.y - 12.0);
    let rect = Rect::from_min_size(corner, size).translate(shift(canvas.whole, corner, size));
    painter.rect(rect, 4.0, BAR, Stroke::new(1.0, EDGE), StrokeKind::Inside);
    painter.galley(rect.min + vec2(8.0, 4.0), galley, Color32::WHITE);
    labeled(ui, ui.id().with("bulle du geste"), rect, &text);
}

/// De combien pousser une bulle de `size` posée en `corner` pour qu'elle
/// reste dans `whole`.
fn shift(whole: Rect, corner: Pos2, size: Vec2) -> Vec2 {
    let x = (whole.right() - (corner.x + size.x)).min(0.0);
    let y = (whole.top() - corner.y).max(0.0);
    vec2(x, y)
}

/// Ce que la bulle dit de `preview` dans `scene` ; `None` pour un fondu,
/// ou un clip que la scène ne porte pas.
fn said(scene: &Scene, preview: &Preview) -> Option<String> {
    match preview {
        Preview::Clips { placed, .. } => {
            let first = placed.first()?;
            let before = span_of(scene, first)?;
            Some(moved(before, first.span))
        }
        Preview::Medium { span, .. } => Some(span.start().to_string()),
        Preview::Fade { .. } => None,
    }
}

/// Ce que la bulle dit d'un roll, d'un slip ou d'un slide : « Rouler la
/// coupe · +7 images », « Glisser le contenu · −12 images · limite ».
fn told(readout: Readout) -> String {
    let name = match readout.gesture {
        Gesture::Roll => "Rouler la coupe",
        Gesture::Slip => "Glisser le contenu",
        Gesture::Slide => "Faire coulisser",
    };
    let count = readout.frames.unsigned_abs();
    let sign = match readout.frames.signum() {
        1 => "+",
        -1 => "−",
        _ => "",
    };
    let unit = if count > 1 { "images" } else { "image" };
    let stop = if readout.stopped { " · limite" } else { "" };
    format!("{name} · {sign}{count} {unit}{stop}")
}

/// L'intervalle que la scène donne au clip ou au calque de `placed`.
fn span_of(scene: &Scene, placed: &Placed) -> Option<TimeRange> {
    let blocks = scene
        .lanes()
        .iter()
        .flat_map(|lane| lane.clips.items().iter().chain(lane.layers.items()));
    let mut found = blocks.filter(|block| block.id == placed.clip);
    found.next().map(|block| block.span)
}

/// La borne qui a bougé de `before` à `after`, et de combien ; un
/// rognage, dont la durée change, dit en plus quel bord il rogne, pour
/// qu'on voie qu'on a pris le côté d'un bord commun et non sa coupe.
fn moved(before: TimeRange, after: TimeRange) -> String {
    let kept = after.duration() == before.duration();
    let (from, to, name) = if after.start() == before.start() {
        (before.end(), after.end(), "Rogner la fin · ")
    } else {
        (before.start(), after.start(), "Rogner le début · ")
    };
    let name = if kept { "" } else { name };
    format!("{name}{to} ({})", signed(to, from))
}

/// L'écart de `from` à `to`, signé.
fn signed(to: Timecode, from: Timecode) -> String {
    match (to.checked_sub(from), from.checked_sub(to)) {
        (Ok(ahead), _) if ahead >= Timecode::ZERO => format!("+{ahead}"),
        (_, Ok(behind)) => format!("−{behind}"),
        _ => String::new(),
    }
}

#[cfg(test)]
mod tests {
    use svarog_timeline::{TimeRange, Timecode};

    use super::{moved, told};
    use crate::domain::{Gesture, Readout};

    type TestResult = Result<(), Box<dyn std::error::Error>>;

    fn span(start: i64, length: i64) -> Result<TimeRange, svarog_timeline::Error> {
        TimeRange::new(Timecode::new(start, 1)?, Timecode::new(length, 1)?)
    }

    #[test]
    fn a_move_says_its_new_start_and_how_far() -> TestResult {
        assert_eq!(
            moved(span(3, 3)?, span(4, 3)?),
            "00:00:04.000 (+00:00:01.000)"
        );
        Ok(())
    }

    #[test]
    fn a_move_back_is_signed_minus() -> TestResult {
        assert_eq!(
            moved(span(3, 3)?, span(1, 3)?),
            "00:00:01.000 (−00:00:02.000)"
        );
        Ok(())
    }

    #[test]
    fn a_roll_says_its_gesture_and_its_frames() {
        let readout = |gesture, frames, stopped| Readout {
            gesture,
            frames,
            stopped,
        };
        assert_eq!(
            told(readout(Gesture::Roll, 7, false)),
            "Rouler la coupe · +7 images"
        );
        assert_eq!(
            told(readout(Gesture::Slip, -12, true)),
            "Glisser le contenu · −12 images · limite"
        );
        assert_eq!(
            told(readout(Gesture::Slide, 1, false)),
            "Faire coulisser · +1 image"
        );
    }

    #[test]
    fn a_trim_of_the_end_says_its_new_end() -> TestResult {
        assert_eq!(
            moved(span(3, 3)?, span(3, 2)?),
            "Rogner la fin · 00:00:05.000 (−00:00:01.000)"
        );
        Ok(())
    }

    #[test]
    fn a_trim_of_the_start_says_its_new_start() -> TestResult {
        assert_eq!(
            moved(span(3, 3)?, span(4, 2)?),
            "Rogner le début · 00:00:04.000 (+00:00:01.000)"
        );
        Ok(())
    }
}
