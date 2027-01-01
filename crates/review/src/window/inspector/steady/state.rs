//! Où en est l'analyse de stabilisation du média d'un clip, au pied de la
//! carte « Stabilisation » (SV-522) : prête, en cours — sa barre et
//! « Annuler » —, en attente, annulée, échouée, ou impossible sur ce
//! poste.
//!
//! **Tant qu'elle n'est pas prête, la carte dit que le clip se lit tel
//! quel** : rien n'a l'air stabilisé sans l'être.

use egui::{Button, ProgressBar, RichText, Ui};

use super::super::super::style::{MUTED, TOLD};
use crate::domain::{Analysis, Steadying};

/// Le bouton qui arrête l'analyse en cours.
pub(in crate::window) const CANCEL: &str = "Annuler l'analyse";
/// Ce qu'une analyse prête dit.
const READY: &str = "Analyse prête : le clip se lit stabilisé.";
/// Ce qu'une analyse pas finie rappelle.
pub(in crate::window) const UNSTEADY: &str =
    "Lu sans stabilisation tant que l'analyse n'est pas finie.";
/// Ce qu'une analyse pas encore lancée dit.
const WAITING: &str = "Analyse en attente";
/// Ce qu'une analyse annulée dit.
const CANCELLED: &str = "Analyse annulée : changer un réglage la relance.";

/// L'état de `analysis`, ou l'attente sans lui ; vrai si « Annuler » est
/// cliqué.
pub(super) fn show(ui: &mut Ui, analysis: Option<&Analysis>, open: bool) -> bool {
    ui.add_space(6.0);
    let state = analysis.map_or(&Steadying::Waiting, |analysis| &analysis.state);
    let cancelled = match state {
        Steadying::Ready => {
            ui.label(RichText::new(READY).color(MUTED));
            return false;
        }
        Steadying::Analyzing(permille) => analyzing(ui, *permille, open),
        Steadying::Waiting => {
            ui.add(ProgressBar::new(0.0).text(WAITING));
            false
        }
        Steadying::Cancelled => told(ui, CANCELLED),
        Steadying::Failed(reason) => told(ui, &format!("Échec de l'analyse : {reason}")),
        Steadying::Unavailable(reason) => told(ui, reason),
    };
    ui.label(RichText::new(UNSTEADY).color(TOLD));
    cancelled
}

/// La barre d'une analyse en cours, et « Annuler ».
fn analyzing(ui: &mut Ui, permille: u16, open: bool) -> bool {
    let part = f32::from(permille) / 1_000.0;
    let bar = ProgressBar::new(part).text(format!("Analyse · {} %", permille / 10));
    ui.add(bar);
    ui.add_enabled(open, Button::new(CANCEL)).clicked()
}

/// `text`, dit en couleur d'alerte ; jamais d'annulation.
fn told(ui: &mut Ui, text: &str) -> bool {
    ui.label(RichText::new(text).color(TOLD));
    false
}
