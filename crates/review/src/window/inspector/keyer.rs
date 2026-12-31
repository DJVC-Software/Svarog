//! La carte « Incrustation » de l'inspecteur d'un clip vidéo (SV-447) :
//! la couleur du fond, prise à la pipette sur le moniteur ou posée d'un
//! clic (« Vert », « Bleu »), puis sa tolérance, son adoucissement et la
//! suppression du débordement, glissés comme toute section (`dial.rs`).
//!
//! **Sans couleur, rien ne part** : les réglages se montrent à leur
//! défaut, mais une incrustation n'existe que par son fond.
//! « Réinitialiser » la retire, en un pas.

use egui::{Button, Color32, Sense, Ui, vec2};
use svarog_timeline::{Key, Rgb, VideoEffects};

use super::super::style::MUTED;
use super::super::{Ask, dropper};
use super::clip::Clip;
use super::column;
use super::dial::{Asked, Held, Member, Panel, clamped, member, section};
use crate::domain::Edit;

/// Les trois réglages, dans l'ordre de la carte.
const MEMBERS: [Member; 3] = [
    member("Tolérance", "%", 0.5),
    member("Adoucissement", "%", 0.5),
    member("Débordement", "%", 0.5),
];

/// Le libellé du bouton qui arme la pipette.
pub(in crate::window) const PIPETTE: &str = "Pipette";

/// Ce que la carte montre et demande.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
struct Keying {
    color: Option<Rgb>,
    levels: [i32; 3],
    /// Vrai quand « Pipette » vient d'être cliquée.
    armed: bool,
}

/// La carte, et comment elle lit et écrit ses réglages.
const PANEL: Panel<Keying> = Panel {
    title: "Incrustation",
    members: &MEMBERS,
    neutral: Keying {
        color: None,
        levels: [30, 10, 50],
        armed: false,
    },
    read,
    write,
    more: Some(screen_row),
};

/// La carte du clip vidéo `clip`, réglable si `open` ; ce qu'un geste y
/// demande.
pub(super) fn card(ui: &mut Ui, clip: &Clip<'_>, open: bool) -> Option<Ask> {
    let block = clip.block;
    let effects: &VideoEffects = block.video_effects.as_ref()?;
    let held = Held {
        clip: &block.id,
        value: shown(effects.key),
        open,
        marks: &[],
    };
    let Asked::Value(wanted) = section(ui, &PANEL, &held)? else {
        return None;
    };
    if wanted.armed {
        dropper::arm(ui.ctx(), &block.id);
        return None;
    }
    let key = wanted.color.map(|color| Key {
        color,
        tolerance: clamped(wanted.levels[0]),
        softness: clamped(wanted.levels[1]),
        spill: clamped(wanted.levels[2]),
    });
    Edit::key(clip.scene, &block.id, key).map(Ask::Write)
}

/// Ce que la carte montre de `key`.
fn shown(key: Option<Key>) -> Keying {
    key.map_or(PANEL.neutral, |key| Keying {
        color: Some(key.color),
        levels: [key.tolerance, key.softness, key.spill].map(svarog_timeline::Level::value),
        armed: false,
    })
}

/// Le réglage de rang `rank`.
fn read(keying: Keying, rank: usize) -> i32 {
    keying.levels.get(rank).copied().unwrap_or_default()
}

/// `keying` dont le réglage de rang `rank` vaut `value`, borné.
fn write(keying: Keying, rank: usize, value: i32) -> Keying {
    let mut changed = keying;
    if let Some(slot) = changed.levels.get_mut(rank) {
        *slot = value.clamp(0, 100);
    }
    changed
}

/// La ligne du fond : sa couleur, la pipette et deux fonds courants.
fn screen_row(ui: &mut Ui, held: &Held<'_, Keying>) -> Option<Keying> {
    column::label(ui, "Fond");
    let armed = dropper::armed(ui.ctx()).as_ref() == Some(held.clip);
    let asked = ui
        .horizontal(|ui| {
            swatch(ui, held.value.color);
            let pipette = Button::new(PIPETTE).selected(armed);
            let hint = "Puis un clic sur le moniteur, à la couleur du fond";
            let mut asked = None;
            if ui
                .add_enabled(held.open, pipette)
                .on_hover_text(hint)
                .clicked()
            {
                asked = Some(Keying {
                    armed: true,
                    ..held.value
                });
            }
            for (name, color) in [
                ("Vert", Rgb { r: 0, g: 255, b: 0 }),
                ("Bleu", Rgb { r: 0, g: 0, b: 255 }),
            ] {
                if ui.add_enabled(held.open, Button::new(name)).clicked() {
                    asked = Some(Keying {
                        color: Some(color),
                        ..held.value
                    });
                }
            }
            asked
        })
        .inner;
    ui.end_row();
    asked
}

/// Un carré de la couleur `color`, ou barré sans couleur.
fn swatch(ui: &mut Ui, color: Option<Rgb>) {
    let (place, _) = ui.allocate_exact_size(vec2(18.0, 18.0), Sense::hover());
    let painter = ui.painter();
    if let Some(Rgb { r, g, b }) = color {
        painter.rect_filled(place, 3.0, Color32::from_rgb(r, g, b));
    } else {
        let corners = [place.left_bottom(), place.right_top()];
        painter.line_segment(corners, egui::Stroke::new(1.5, MUTED));
    }
}
