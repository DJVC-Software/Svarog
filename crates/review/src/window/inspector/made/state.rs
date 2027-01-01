//! Où en est la génération du média, en tête de la carte « Généré par … »
//! (SV-513) : prêt, en cours — sa barre, la part faite et ce qui reste à
//! attendre, et « Annuler » —, échoué et pourquoi, jamais généré, ou servi
//! d'une autre recette.
//!
//! **Un échec se dit en clair et garde l'ancien fichier** : le serveur
//! n'adopte une sortie qu'une fois la génération finie et vérifiée, et la
//! carte rappelle que le clip montre encore la précédente.

use egui::{Button, ProgressBar, RichText, Ui};

use super::super::super::style::{MUTED, TOLD};
use crate::domain::{Generation, Making};

/// Le bouton qui arrête la génération en cours.
const CANCEL: &str = "Annuler la génération";
/// Ce qu'un média prêt dit.
const READY: &str = "Prêt";
/// Ce qu'un échec dit, avant sa raison.
const FAILED: &str = "Échec";
/// Ce qu'un échec rappelle.
const KEPT: &str = "Le clip garde le fichier d'avant.";
/// Ce qu'un média jamais généré dit.
const NEVER: &str = "Pas encore généré";
/// Ce qu'un fichier d'une autre recette dit.
const STALE: &str = "Fichier d'une autre recette";

/// L'état de `made` ; vrai si « Annuler » est cliqué.
pub(super) fn show(ui: &mut Ui, made: &Generation, open: bool) -> bool {
    if let Some(why) = &made.unavailable {
        ui.label(RichText::new(format!("Extension absente : {why}")).color(TOLD));
    }
    match &made.making {
        Making::Ready => {
            ui.label(RichText::new(READY).color(MUTED));
            false
        }
        Making::Generating { permille, .. } => generating(ui, &made.making, *permille, open),
        Making::Failed(reason) => {
            ui.label(RichText::new(format!("{FAILED} : {reason}")).color(TOLD));
            ui.label(RichText::new(KEPT).color(MUTED));
            false
        }
        Making::NeverGenerated => {
            ui.label(RichText::new(NEVER).color(MUTED));
            false
        }
        Making::Stale => {
            ui.label(RichText::new(STALE).color(TOLD));
            false
        }
    }
}

/// La barre d'une génération en cours, ce qui reste, et « Annuler ».
fn generating(ui: &mut Ui, making: &Making, permille: u16, open: bool) -> bool {
    let part = f32::from(permille) / 1_000.0;
    let percent = permille / 10;
    let bar = ProgressBar::new(part).text(format!("Génération · {percent} %"));
    ui.add(bar);
    let left = making.remaining().map_or_else(
        || "Durée estimée dans un instant…".to_owned(),
        |left| format!("Environ {} s restantes", left.as_secs().max(1)),
    );
    ui.label(RichText::new(left).color(MUTED));
    ui.add_enabled(open, Button::new(CANCEL)).clicked()
}
