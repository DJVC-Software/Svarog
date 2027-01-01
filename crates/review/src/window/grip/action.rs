//! Ce que la main fait d'une touche ou d'une entrée du menu du clic droit
//! (SV-398, SV-399) : une seule écriture, ou rien. Le clavier (`keyed.rs`,
//! `scrap.rs`) et le menu (`menu.rs`) disent l'action ; elle se juge ici,
//! sur la sélection et la scène.
//!
//! **Couper** prend le clip du dernier clic, ou toutes les pistes quand
//! rien n'est choisi, comme `CapCut` ; un calque choisi ne se coupe pas.
//! **Copier** n'écrit rien : il garde les clips choisis, que **Coller**
//! écrase à la tête de lecture, leurs écarts et leurs pistes gardés, et que
//! **Dupliquer** insère chacun après lui, en un seul appel
//! (`domain/edit/copy.rs`, SV-404). **Lier** lie toute la sélection, **Délier**
//! sort le clip du dernier clic de son groupe ; **Imbriquer** fait de la
//! sélection un bloc, **Désimbriquer** rend le bloc du dernier clic à ses
//! clips (SV-525). **Supprimer** retire toute
//! la sélection d'un appel, ou le titre choisi. **Fondre** pose ou retire
//! le fondu enchaîné d'une coupe du clip du dernier clic
//! (`domain/edit/fades.rs`, SV-400).
//!
//! **Coller les réglages** pose ceux de l'image du clip copié sur chaque
//! clip choisi (`domain/edit/looks.rs`) ; **Décaler** bouge la sélection
//! d'une trame (`domain/edit/nudge.rs`), chacun en un seul lot (SV-466).
//! **Glisser**, **faire coulisser** et **rouler** portent sur le clip du
//! dernier clic (`domain/edit/glide.rs`, SV-468) ; **D** choisit le clip
//! sous la tête de lecture, sans rien écrire (`pick.rs`).
//!
//! **Rien pendant un geste tenu ou un appel en vol**, sauf la copie, qui
//! n'appelle rien.

use svarog_timeline::{SpeedRamp, Timecode};

use super::Hand;
use crate::domain::{
    Copied, Edit, FREEZE_HOLD, Gap, Glide, ItemId, Looks, Scene, Stage, read_seconds,
};

/// Une action de la main sur la sélection.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(in crate::window) enum Action {
    /// Couper toutes les pistes à la tête de lecture.
    SplitAll,
    /// Couper le clip choisi à la tête de lecture, ou toutes les pistes.
    Split,
    /// Poser un marqueur à la tête de lecture.
    Marker,
    /// Annuler.
    Undo,
    /// Rétablir.
    Redo,
    /// Copier les clips choisis.
    Copy,
    /// Coller la copie à la tête de lecture.
    Paste,
    /// Dupliquer chaque clip choisi après lui.
    Duplicate,
    /// Coller les réglages copiés sur chaque clip choisi (SV-466).
    PasteLooks,
    /// Décaler chaque clip choisi d'autant de trames (SV-466).
    Nudge(i64),
    /// Glisser le contenu du clip du dernier clic, ou le faire coulisser,
    /// d'autant de trames (SV-468).
    Glide(Glide, i64),
    /// Rouler jusqu'à la tête de lecture la coupe la plus proche sur la
    /// piste du clip du dernier clic (SV-468).
    Roll,
    /// Choisir le clip sous la tête de lecture (SV-468) ; rien n'est écrit.
    Under,
    /// Lier la sélection.
    Link,
    /// Délier le clip du dernier clic.
    Unlink,
    /// Faire de la sélection un seul bloc (SV-525).
    Nest,
    /// Rendre à ses clips le bloc du dernier clic (SV-525).
    Unnest,
    /// Retirer la sélection, son trou refermé ou laissé.
    Delete(Gap),
    /// Poser ou retirer le fondu enchaîné de la coupe à cet instant, sur la
    /// piste du clip du dernier clic ; à la tête de lecture sans instant.
    Fade(Option<Timecode>),
    /// Figer deux secondes l'image que le clip du dernier clic montre à la
    /// tête de lecture (SV-428).
    Freeze,
    /// Retourner le sens du clip du dernier clic.
    Reverse,
    /// Rejouer le clip du dernier clic en rampe de vitesse.
    Ramp(SpeedRamp),
}

impl Hand {
    /// Vrai si une copie attend d'être collée : le menu Édition grise
    /// « Coller » sans elle (SV-418).
    pub(in crate::window) const fn has_copy(&self) -> bool {
        self.copied.is_some()
    }

    /// Vrai si des réglages copiés attendent d'être collés (SV-466).
    pub(in crate::window) const fn has_looks(&self) -> bool {
        self.looks.is_some()
    }

    /// Vrai si `action` est de celles qui n'écrivent rien, menée ici :
    /// copier, choisir sous la tête de lecture ; elles passent même
    /// pendant un appel.
    fn unwritten(&mut self, scene: &Scene, stage: &Stage, action: Action) -> bool {
        match action {
            Action::Copy => {
                if let Some(copied) = Copied::of(scene, &self.chosen()) {
                    self.copied = Some(copied);
                }
                let last = self.selected().cloned();
                self.looks = last.as_ref().and_then(|clip| Looks::of(scene, clip));
                true
            }
            Action::Under => {
                self.under(scene, stage.playhead);
                true
            }
            _ => false,
        }
    }

    /// L'écriture que `action` demande sur la scène que la vue, à
    /// `stage`, montre ; `None` si rien ne part.
    pub(in crate::window) fn act(
        &mut self,
        scene: &Scene,
        stage: &Stage,
        action: Action,
    ) -> Option<Edit> {
        if self.unwritten(scene, stage, action) || self.busy || self.holding() {
            return None;
        }
        let last = self.selected().cloned();
        let history = &scene.facts().history;
        match action {
            Action::Split if self.selected.is_some() => {
                Edit::split(scene, last.as_ref()?, stage.playhead)
            }
            Action::Split | Action::SplitAll => Edit::split_all(scene, stage),
            Action::Marker => Some(Edit::marker(stage.playhead)),
            Action::Undo => history.undo.is_some().then(Edit::undo),
            Action::Redo => history.redo.is_some().then(Edit::redo),
            Action::Paste => Edit::paste(scene, self.copied.as_ref()?, stage),
            Action::Duplicate => Edit::duplicate(scene, &self.chosen()),
            Action::PasteLooks => Edit::paste_looks(scene, self.looks.as_ref()?, &self.chosen()),
            Action::Nudge(frames) => Edit::nudge(scene, &self.chosen(), frames),
            Action::Link => Edit::link(scene, &self.chosen()),
            Action::Unlink => Edit::unlink(scene, last.as_ref()?),
            Action::Nest => Edit::nest(scene, &self.chosen()),
            Action::Unnest => Edit::unnest(scene, last.as_ref()?),
            Action::Delete(gap) => Edit::scrap(scene, &self.chosen(), gap)
                .or_else(|| Edit::remove(scene, last.as_ref()?)),
            Action::Fade(at) => {
                Edit::cross_fade(scene, last.as_ref()?, at.unwrap_or(stage.playhead))
            }
            Action::Freeze
            | Action::Reverse
            | Action::Ramp(_)
            | Action::Glide(..)
            | Action::Roll => on_clip(scene, last.as_ref()?, action, stage.playhead),
            Action::Copy | Action::Under => None,
        }
    }
}

/// L'écriture que `action` demande sur le clip `clip` : son temps
/// (SV-428), une image figée tenant [`FREEZE_HOLD`], ou un glissement et
/// un roulement (SV-468).
fn on_clip(scene: &Scene, clip: &ItemId, action: Action, playhead: Timecode) -> Option<Edit> {
    match action {
        Action::Freeze => Edit::freeze(scene, clip, playhead, read_seconds(FREEZE_HOLD)?),
        Action::Reverse => Edit::reverse(scene, clip),
        Action::Ramp(ramp) => Edit::ramp(scene, clip, ramp),
        Action::Glide(glide, frames) => Edit::glide(scene, clip, glide, frames),
        Action::Roll => Edit::roll(scene, clip, playhead),
        _ => None,
    }
}
