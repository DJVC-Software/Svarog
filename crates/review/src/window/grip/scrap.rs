//! Suppr et Maj+Suppr sur les clips choisis (SV-364, SV-399) : ils se
//! retirent, leurs trous refermés ou laissés, par un seul
//! `ripple_delete_clips` ou `lift_clips` (`domain/edit/clip.rs`).
//!
//! **Un titre choisi se retire aussi** (SV-380), par le `delete` du bouton
//! `Retirer` de l'inspecteur : un calque ne laisse aucun trou à refermer,
//! Maj n'y change rien.
//!
//! **Retour arrière aussi.** Sur un Mac, la touche marquée « delete » est
//! celle qu'egui nomme `Backspace` : la seule que le clavier porte pour
//! effacer.
//!
//! **Maj d'abord.** egui tient une touche sans modificateur pour pressée
//! sous Maj aussi (`Modifiers::matches_logically`), comme COMMAND+B sous
//! COMMAND+MAJ+B : lue en premier, Suppr prendrait Maj+Suppr.
//!
//! **Aucun retrait sous un champ de texte** : Suppr et Retour arrière y
//! effacent ce qu'on tape, et l'inspecteur tient un champ pour le clip
//! choisi, sa vitesse.

use egui::{InputState, Key, Modifiers, Ui};

use super::{Action, Hand};
use crate::domain::{Edit, Gap, Scene, Stage};

/// Les touches qui retirent.
const KEYS: [Key; 2] = [Key::Delete, Key::Backspace];

impl Hand {
    /// Suppr ou Maj+Suppr : le retrait des clips choisis (SV-399), ou du
    /// titre choisi, sauf pendant un geste ou un appel en vol, ou quand un
    /// champ de texte tient le clavier.
    pub(super) fn scrap(&mut self, ui: &Ui, scene: &Scene, stage: &Stage) -> Option<Edit> {
        if ui.ctx().text_edit_focused() {
            return None;
        }
        let gap = ui.ctx().input_mut(pressed)?;
        self.act(scene, stage, Action::Delete(gap))
    }
}

/// Ce que demande la touche de retrait pressée pendant l'image, prise ;
/// `None` sans elle.
fn pressed(input: &mut InputState) -> Option<Gap> {
    let mut consumed = |modifiers| KEYS.iter().any(|key| input.consume_key(modifiers, *key));
    if consumed(Modifiers::SHIFT) {
        Some(Gap::Leave)
    } else {
        consumed(Modifiers::NONE).then_some(Gap::Close)
    }
}
