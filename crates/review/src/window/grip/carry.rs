//! Le port d'un média de la liste jusqu'à une piste (SV-350), côté
//! fenêtre : où est le pointeur, image après image, puis le dépôt. Ce que
//! le port propose se décide dans le domaine (`domain/grip/carry.rs`).
//!
//! **Le port commence dans la liste**, à l'image où egui décide glissé un
//! appui sur la ligne d'un média, au-delà de six pixels (`library.rs`) ;
//! en deçà, c'est un clic, qui le fait décrire. Comme un glissé de clip,
//! il ne commence ni pendant un appel en vol ni pendant un autre geste, et
//! il retient la relecture de suivi jusqu'au dépôt ([`Hand::holding`]) :
//! partie pendant le port, elle ferait tomber le dépôt, le modèle
//! n'acceptant aucune écriture avant sa réponse.
//!
//! **Le pointeur se lit comme celui d'un glissé** : la piste dont la rangée
//! passe sous lui (`lanes::under`), et son écart au bord gauche du temps,
//! en pixels entiers. Hors de la part où le temps se dessine, ou des
//! rangées, il n'y a nulle part où déposer : l'aperçu tombe, et le
//! relâchement n'envoie rien. Échap abandonne le port. L'aperçu d'un dépôt
//! reste montré jusqu'à la réponse de son écriture, comme celui d'un geste.

use egui::{Key, Pos2, Ui};

use super::Hand;
use crate::domain::{Carry, Edit, Scene, Spot, Stage};
use crate::window::lanes;
use crate::window::timeline::{Canvas, offset};

impl Hand {
    /// Le média `medium` pris dans la liste : le port commence, sauf
    /// pendant un appel en vol ou un autre geste.
    pub(in crate::window) fn carry(&mut self, medium: &str) {
        if !self.busy && !self.holding() {
            self.carry = Some(Carry::new(medium));
        }
    }

    /// Le média porté suit le pointeur ; au relâchement, l'insertion que
    /// son dépôt propose, et son aperçu reste en attente de la réponse.
    pub(in crate::window) fn carried(
        &mut self,
        ui: &Ui,
        scene: &Scene,
        canvas: &Canvas,
    ) -> Option<Edit> {
        let carry = self.carry.as_mut()?;
        let (escape, at, down) = ui.input(|input| {
            let pointer = &input.pointer;
            let escape = input.key_pressed(Key::Escape);
            (escape, pointer.interact_pos(), pointer.primary_down())
        });
        if escape {
            self.carry = None;
            return None;
        }
        let stage = Stage {
            view: canvas.view,
            playhead: canvas.playhead,
            beats: std::sync::Arc::clone(&canvas.beats),
        };
        carry.over(scene, &stage, at.and_then(|at| spot(canvas, scene, at)));
        if down {
            return None;
        }
        let carry = self.carry.take()?;
        let shown = carry.preview().cloned();
        let edit = carry.release()?;
        self.pending = shown;
        Some(edit)
    }
}

/// Où le pointeur en `at` déposerait : la piste dont la rangée passe sous
/// lui, et son écart au bord gauche du temps ; `None` hors de la part où
/// le temps se dessine, ou des rangées.
fn spot<'s>(canvas: &Canvas, scene: &'s Scene, at: Pos2) -> Option<Spot<'s>> {
    if !canvas.area.x_range().contains(at.x) {
        return None;
    }
    let track = lanes::under(canvas, scene, at.y)?;
    let x = offset(at.x - canvas.area.left());
    Some(Spot { track, x })
}
