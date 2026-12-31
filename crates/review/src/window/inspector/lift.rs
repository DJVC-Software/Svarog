//! La hauteur d'une réplique incrustée (SV-486), dans la carte
//! « Réplique » : un curseur qui la monte ou la descend, et un champ où
//! l'on tape le pour cent, vide pour la remettre à la marge du style.
//!
//! **La réplique entière bouge**, pour toute sa durée : la hauteur est un
//! passage de son début à sa fin (`domain/subtitles/lift.rs`), que le
//! rendu et la lecture lisent du même style.

use egui::{Id, Label, RichText, Ui};

use super::super::style::MUTED;
use super::gauge::{self, Gauge, Gauged};
use crate::domain::Subtitles;

/// Le libellé de la ligne.
const LABEL: &str = "Hauteur";

/// Ce que la ligne dit sous le curseur, sur la largeur du curseur et de
/// son champ : d'une seule ligne, elle faisait la carte plus large que
/// l'inspecteur, qui la coupait sans marge ni bordure (SV-503).
const HINT: &str = "Glisse pour la monter, vide le champ pour la remettre en bas.";

/// Ce que le curseur montre d'une réplique à la marge du style.
const AT_MARGIN: i32 = 90;

/// Ce qu'un geste fini demande de la hauteur.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum Lifted {
    /// Le bas de la réplique à ce pour cent.
    At(i32),
    /// La réplique remise à la marge du style.
    Back,
}

impl Lifted {
    /// La hauteur que l'écriture pose, `None` pour la marge.
    pub(super) const fn height(self) -> Option<i32> {
        match self {
            Self::At(y) => Some(y),
            Self::Back => None,
        }
    }
}

/// La ligne de la hauteur de la réplique de rang `cue`, si les sous-titres
/// sont incrustés ; ce qu'un geste fini demande.
pub(super) fn row(
    ui: &mut Ui,
    (subtitles, cue): (&Subtitles, usize),
    open: bool,
) -> Option<Lifted> {
    subtitles.style()?;
    let held = subtitles.height_of(cue);
    let id = Id::new(("réplique", subtitles.language(), cue, LABEL));
    let field = id.with("champ");
    let typing = ui.memory(|memory| memory.has_focus(field));
    let mut typed = ui
        .data(|data| data.get_temp::<String>(id))
        .filter(|_| typing)
        .unwrap_or_else(|| held.map(|y| y.to_string()).unwrap_or_default());
    let gauge = Gauge {
        label: LABEL,
        id: field,
        unit: "%",
        range: (5, 100),
        neutral: AT_MARGIN,
        steps: (0.25, 1.0),
        open,
    };
    let face = |y: i32| format!("{y} %");
    let asked = gauge.row(ui, (held.unwrap_or(AT_MARGIN), &face), &mut typed);
    ui.data_mut(|data| data.insert_temp(id, typed.clone()));
    ui.label("");
    hint(ui);
    ui.end_row();
    match asked? {
        Gauged::Dragged(y) => Some(Lifted::At(y)),
        Gauged::Entered => {
            let typed = typed.trim();
            if typed.is_empty() {
                return Some(Lifted::Back);
            }
            typed
                .parse::<i32>()
                .ok()
                .map(|y| Lifted::At(y.clamp(0, 100)))
        }
    }
}

/// L'aide sous le curseur, repliée à la largeur de la ligne qu'elle suit.
fn hint(ui: &mut Ui) {
    let width = gauge::width(ui);
    ui.scope(|ui| {
        ui.set_max_width(width);
        ui.add(Label::new(RichText::new(HINT).small().color(MUTED)).wrap());
    });
}
