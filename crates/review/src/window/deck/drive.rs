//! Ce que les touches de lecture font de la lecture (SV-481) : Espace lit
//! en avant à ×1 ou arrête ; L et J lisent dans leur sens à l'arrêt, et
//! pendant la lecture doublent la vitesse dans le même sens ou repartent
//! à ×1 dans l'autre ; K arrête ; K tenu, L et J mènent la tête de
//! lecture d'une trame, la lecture arrêtée ; Ctrl+L met ou ôte la boucle.
//!
//! **Le bouton du moniteur et le menu font de même** : Lire comme
//! Espace, Boucle comme Ctrl+L.

use super::super::Window;
use super::super::keys::{self, Drive, Leap};
use crate::domain::{Call, Phase, Shuttle};

impl Window {
    /// L'appel que `drive` fait partir : la lecture demandée, s'il y en a
    /// une à demander.
    pub(in crate::window) fn drive(&mut self, drive: Drive) -> Option<Call> {
        let on = self.review.playback().on();
        match drive {
            Drive::Toggle => {
                self.deck.shuttle = Shuttle::FORWARD;
                self.review.toggle(self.sight.playhead)
            }
            Drive::Shuttle(backward) if on => {
                self.deck.shuttle = self.deck.shuttle.faster(backward);
                None
            }
            Drive::Shuttle(backward) => {
                self.deck.shuttle = Shuttle::toward(backward);
                self.review.toggle(self.sight.playhead)
            }
            Drive::Halt => {
                if on {
                    self.review.stop();
                }
                None
            }
            Drive::Step(count) => {
                if on {
                    self.review.stop();
                }
                self.step(count);
                None
            }
            Drive::Loop => {
                self.deck.looping = !self.deck.looping;
                None
            }
        }
    }

    /// La tête de lecture menée de `count` trames, comme les flèches.
    fn step(&mut self, count: i64) {
        let Phase::Attached(desk) = self.review.phase() else {
            return;
        };
        let scene = self.inside.scene().unwrap_or(desk.scene());
        if let Some(at) = keys::jump(scene, self.sight.playhead, Leap::Frame(count)) {
            self.sight.playhead = at;
        }
    }
}
