//! Le punch-in du suivi (SV-502) : la réplique, choisie parmi les
//! sous-titres lus sous les pistes et comptée depuis 1 comme le serveur la
//! compte, puis son zoom. Sans sous-titres lus, la liste est grisée et le
//! dit au survol ; sans réplique, le zoom l'est aussi.

use egui::{Id, Ui};

use super::super::clip::Clip;
use super::super::column;
use super::super::dropdown::Dropdown;
use super::super::gauge::{self, Gauge};
use super::{Tracker, gauged};
use crate::domain::{Cue, Subtitles};

/// Le libellé de la réplique.
const CUE: &str = "Réplique";
/// Le libellé du zoom du punch-in.
const PUNCH: &str = "Zoom du punch-in";
/// Ce que la liste des répliques montre sans punch-in.
pub(in crate::window) const NONE: &str = "Aucune";
/// Les bornes du zoom d'un punch-in, en pour cent.
const PUNCHES: (i32, i32) = (101, 400);
/// Le zoom d'un punch-in que le serveur prend par défaut.
pub(super) const PUNCH_ZOOM: i32 = 130;
/// Les caractères d'une réplique que la liste montre au plus.
const ABRIDGED: usize = 22;

/// Les lignes du punch-in : la réplique, et son zoom.
pub(super) fn rows(ui: &mut Ui, clip: &Clip<'_>, tracker: &mut Tracker, open: bool) {
    let named = column::label(ui, CUE);
    let subtitles = clip.subtitles;
    ui.add_enabled_ui(open && subtitles.is_some(), |ui| {
        cues(ui, subtitles, &mut tracker.cue, named.id);
    })
    .response
    .on_disabled_hover_text("Lis d'abord les sous-titres, sous les pistes");
    ui.end_row();
    let gauge = Gauge {
        label: PUNCH,
        id: Id::new(("suivi", &clip.block.id, PUNCH)),
        unit: "%",
        range: PUNCHES,
        neutral: PUNCH_ZOOM,
        steps: (1.0, 5.0),
        open: open && tracker.cue.is_some(),
    };
    let percent = |value: i32| format!("{value} %");
    let read = |text: &str| text.parse::<i32>().ok();
    let held = (tracker.punch, &percent as super::Face<'_>);
    if let Some(value) = gauged(ui, &gauge, held, (tracker.punch.to_string(), &read)) {
        tracker.punch = value.clamp(PUNCHES.0, PUNCHES.1);
    }
}

/// La liste des répliques de `subtitles`, `Aucune` en tête, nommée par le
/// libellé `label`.
fn cues(ui: &mut Ui, subtitles: Option<&Subtitles>, chosen: &mut Option<u32>, label: Id) {
    let cues = subtitles.map_or(&[][..], Subtitles::cues);
    let shown = cues
        .iter()
        .zip(1_u32..)
        .find(|(_, number)| Some(*number) == *chosen)
        .map_or_else(|| NONE.to_owned(), |(cue, number)| named(number, cue));
    let list = Dropdown {
        id: Id::new("punch-in-réplique"),
        shown: &shown,
        label,
        width: gauge::width(ui),
    };
    let picked = list.show(ui, |ui, choices| {
        let mut picked = choices
            .add(ui, chosen.is_none(), NONE)
            .clicked()
            .then_some(None);
        for (cue, number) in cues.iter().zip(1_u32..) {
            let on = *chosen == Some(number);
            if choices.add(ui, on, &named(number, cue)).clicked() {
                picked = Some(Some(number));
            }
        }
        picked
    });
    if let Some(picked) = picked {
        *chosen = picked;
    }
}

/// La réplique numéro `number`, sa première ligne abrégée.
fn named(number: u32, cue: &Cue) -> String {
    let line = cue.text.lines().next().unwrap_or_default();
    let mut shown: String = line.chars().take(ABRIDGED).collect();
    if line.chars().count() > ABRIDGED {
        shown.push('…');
    }
    format!("{number} · {shown}")
}
