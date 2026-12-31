//! La carte « Temps » de l'inspecteur d'un clip (SV-428) : son sens, les
//! rampes de vitesse, et l'image figée à la tête de lecture, de la durée
//! tapée — deux secondes tant qu'on n'en tape pas d'autre.
//!
//! **Le même geste que le menu du clic droit** (`grip/menu.rs`) : chaque
//! bouton part par la même `Edit` du domaine, un seul appel, un seul pas.
//! La durée de l'image figée se garde d'une image à l'autre dans la
//! mémoire d'egui, pour le clip montré. Elle est un curseur avec unité
//! (SV-482, `gauge.rs`), à l'image près, d'une image à dix secondes : le
//! glisser change la durée sans rien écrire, et le bouton fige.

use egui::{Button, Id, RichText, Ui};
use svarog_timeline::{SpeedRamp, Timecode, TrackKind};

use super::super::style::MUTED;
use super::clip::Clip;
use super::column;
use super::fold::fold;
use super::gauge::{self, Gauge, Gauged};
use crate::domain::{Edit, FREEZE_HOLD, read_seconds, shown_seconds};

/// Le libellé du champ de la durée figée.
const HOLD: &str = "Figer (s)";

/// Les rampes, sous leur nom court.
const RAMPS: [(&str, SpeedRamp); 3] = [
    ("Montante", SpeedRamp::Rising),
    ("Descendante", SpeedRamp::Falling),
    ("Montage", SpeedRamp::Montage),
];

/// La carte ; l'écriture qu'un clic ou Entrée demande.
pub(super) fn show(ui: &mut Ui, clip: &Clip<'_>) -> Option<Edit> {
    let (block, open) = (clip.block, clip.free && !clip.lane.locked);
    fold(ui, "Temps", |ui| {
        let turned = sense(ui, clip, open);
        let ramped = ramps(ui, clip, open && !block.freeze);
        let frozen = if clip.lane.kind == TrackKind::Video {
            held(ui, clip, open && !block.freeze)
        } else {
            None
        };
        turned.or(ramped).or(frozen)
    })
}

/// La bascule du sens, allumée à l'envers.
fn sense(ui: &mut Ui, clip: &Clip<'_>, open: bool) -> Option<Edit> {
    let reverse = clip.block.reverse;
    let toggle = ui.add_enabled(open, Button::selectable(reverse, "Lire à l'envers"));
    let toggle = toggle.on_hover_text("L'image et le son, de la fin vers le début");
    toggle
        .clicked()
        .then(|| Edit::reverse(clip.scene, &clip.block.id))
        .flatten()
}

/// Les trois rampes de vitesse, sur une ligne.
fn ramps(ui: &mut Ui, clip: &Clip<'_>, open: bool) -> Option<Edit> {
    ui.label(RichText::new("Vitesse variable").color(MUTED));
    let mut chosen = None;
    ui.horizontal(|ui| {
        for (label, ramp) in RAMPS {
            if ui.add_enabled(open, Button::new(label)).clicked() {
                chosen = Edit::ramp(clip.scene, &clip.block.id, ramp);
            }
        }
    });
    chosen
}

/// La durée de l'image figée et son bouton ; Entrée dans le champ fige
/// aussi.
fn held(ui: &mut Ui, clip: &Clip<'_>, open: bool) -> Option<Edit> {
    let id = Id::new(("clip", &clip.block.id, HOLD));
    let rate = clip.scene.frame_rate();
    let mut hold = ui
        .data(|data| data.get_temp::<String>(id))
        .unwrap_or_else(|| FREEZE_HOLD.to_owned());
    let neutral = gauge::reach(read_seconds(FREEZE_HOLD)?, rate);
    let gauge = Gauge {
        label: HOLD,
        id: id.with("champ"),
        unit: "s",
        range: (1, gauge::reach(Timecode::new(10, 1).ok()?, rate)),
        neutral,
        steps: (0.5, 1.0),
        open,
    };
    let value = read_seconds(&hold).map_or(neutral, |hold| gauge::frames(hold, rate));
    let face = |frames: i32| gauge::seconds(frames, rate);
    let mut entered = false;
    column::grid(ui, ("figer", &clip.block.id), 2, |ui| {
        match gauge.row(ui, (value, &face), &mut hold) {
            Some(Gauged::Entered) => entered = true,
            Some(Gauged::Dragged(frames)) => {
                if let Some(span) = gauge::span(frames, rate) {
                    hold = shown_seconds(span);
                }
            }
            None => {}
        }
    });
    ui.data_mut(|data| data.insert_temp(id, hold.clone()));
    let pressed = ui.add_enabled(open, Button::new("Figer l'image")).clicked();
    if !(entered || pressed) {
        return None;
    }
    let hold = read_seconds(&hold)?;
    Edit::freeze(clip.scene, &clip.block.id, clip.playhead, hold)
}
