//! Les effets d'extension d'un clip (SV-510), posés après les effets
//! intégrés de sa branche : l'image après `picture.rs`, avant le `pad`
//! d'un clip transformé ; le son après `effects.rs`, avant son volume.
//!
//! ```text
//! [v6]noise=allf=t:alls=40[v7];[v7]vignette=angle=0.63:mode=forward[v8]
//! [a6]aecho=decays=0.40:delays=300:in_gain=0.8:out_gain=0.9[a7]
//! ```
//!
//! **Dans l'ordre de la liste du clip**, chaque effet actif dont le livre
//! connaît la définition ([`EffectBook`](crate::EffectBook)). Un effet
//! désactivé, ou dont l'extension manque, n'ajoute aucun nœud : le projet
//! se rend comme s'il n'y était pas, et c'est la fenêtre qui le dit
//! manquant. Un effet d'une nature se pose sur la branche de cette
//! nature seulement.

use svarog_timeline::Clip;

use crate::effect_book::{EffectKind, Written};
use crate::graph::{AudioLabel, VideoLabel};

use super::Builder;

impl Builder<'_> {
    /// `[label]` passé par les effets d'image d'extension de `clip`.
    pub(super) fn added_video(&mut self, label: VideoLabel, clip: &Clip) -> VideoLabel {
        self.chains(clip, EffectKind::Video)
            .into_iter()
            .fold(label, |label, (name, args)| {
                self.video_node(&name, args, label)
            })
    }

    /// `[label]` passé par les effets de son d'extension de `clip`.
    pub(super) fn added_audio(&mut self, clip: &Clip, label: AudioLabel) -> AudioLabel {
        self.chains(clip, EffectKind::Audio)
            .into_iter()
            .fold(label, |label, (name, args)| {
                self.audio_node(&name, args, label)
            })
    }

    /// Les filtres écrits des effets actifs et connus de nature `kind`.
    fn chains(&self, clip: &Clip, kind: EffectKind) -> Vec<Written> {
        clip.extension_effects
            .iter()
            .filter(|applied| applied.enabled)
            .filter_map(|applied| {
                let definition = self.assets.effects.find(applied)?;
                (definition.kind == kind).then(|| definition.chain(&applied.values))
            })
            .flatten()
            .collect()
    }
}
