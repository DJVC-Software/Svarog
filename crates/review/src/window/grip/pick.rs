//! La sélection de plusieurs clips (SV-399) : le clip du dernier clic,
//! que l'inspecteur montre et que la copie prend, et ceux que Maj+clic,
//! Ctrl+clic ou le rectangle tiré dans le vide (`window/sweep.rs`) ont
//! choisis avec lui. Suppr les retire tous, « Lier » les lie.
//!
//! **Un clic seul remplace la sélection**, comme partout ; sous Maj ou
//! Ctrl, il ajoute le clip, ou le retire s'il en était. Choisir une
//! réplique des sous-titres oublie les clips : l'inspecteur ne montre
//! qu'une chose.

use svarog_timeline::Timecode;

use super::Hand;
use super::chosen::Chosen;
use crate::domain::{ItemId, Lane, Scene};

/// Ce qu'un rectangle tiré, ou un clic dans le vide, fait de la sélection.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(in crate::window) enum Swept {
    /// Un clic dans le vide : plus rien n'est choisi.
    Cleared,
    /// Les clips que le rectangle touche ; ajoutés à la sélection si Maj ou
    /// Ctrl était tenu, à sa place sinon.
    Picked {
        /// Les clips touchés, dans l'ordre des pistes puis du temps.
        clips: Vec<ItemId>,
        /// Vrai pour ajouter.
        adding: bool,
    },
}

impl Hand {
    /// Les clips et calques choisis : les autres, puis celui du dernier
    /// clic ; aucun si c'est une réplique.
    pub(in crate::window) fn chosen(&self) -> Vec<ItemId> {
        let last = self.selected().cloned();
        self.also.iter().cloned().chain(last).collect()
    }

    /// Ce que le rectangle ou le clic dans le vide a fait.
    pub(in crate::window) fn swept(&mut self, swept: Swept) {
        match swept {
            Swept::Cleared => {
                self.selected = None;
                self.also.clear();
            }
            Swept::Picked { clips, adding } => {
                if !adding {
                    self.selected = None;
                    self.also.clear();
                }
                for clip in clips {
                    if !self.chosen().contains(&clip) {
                        self.pick(clip, true);
                    }
                }
            }
        }
    }

    /// `clip` choisi : seul, ou ajouté à la sélection, ou retiré s'il en
    /// était et que `adding` le dit.
    pub(super) fn pick(&mut self, clip: ItemId, adding: bool) {
        if !adding {
            self.also.clear();
            self.selected = Some(Chosen::Item(clip));
            return;
        }
        if self.selected() == Some(&clip) {
            self.selected = self.also.pop().map(Chosen::Item);
        } else if let Some(at) = self.also.iter().position(|other| *other == clip) {
            self.also.remove(at);
        } else {
            if let Some(last) = self.selected().cloned() {
                self.also.push(last);
            }
            self.selected = Some(Chosen::Item(clip));
        }
    }

    /// Le clip sous `playhead` choisi seul (SV-468) : sur la piste du clip
    /// du dernier clic s'il y en a un, sinon sur la première piste, de haut
    /// en bas, qui en porte un. Rien ne change si aucun n'y passe.
    pub(in crate::window) fn under(&mut self, scene: &Scene, playhead: Timecode) {
        let last = self.selected().cloned();
        let on = |lane: &&&Lane| {
            let items = lane.clips.items();
            last.as_ref()
                .is_none_or(|last| items.iter().any(|block| block.id == *last))
        };
        let rows = scene.rows();
        let found = rows.iter().filter(on).find_map(|lane| {
            let items = lane.clips.items();
            let block = items
                .iter()
                .find(|block| block.span.start() <= playhead && playhead < block.span.end());
            block.map(|block| block.id.clone())
        });
        if let Some(clip) = found {
            self.pick(clip, false);
        }
    }
}
