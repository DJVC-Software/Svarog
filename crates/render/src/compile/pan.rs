//! Le panoramique d'une piste ou d'un clip (SV-413), une balance stéréo :
//! chaque canal de sortie est son canal d'entrée, au gain que le domaine
//! donne ([`Pan::gains`]).
//!
//! ```text
//! [a5]pan=args=stereo|c0=1.00*c0|c1=0.30*c1[a6]
//! ```
//!
//! `pan` plutôt que `stereotools` : son gain par canal s'écrit en clair,
//! se relit tel que le domaine l'a calculé, et ne mélange rien d'un canal
//! dans l'autre. La branche est déjà stéréo (`aresample`, `audio.rs`).
//! Aucun nœud au centre : un montage sans réglage garde son graphe.

use svarog_timeline::Pan;

use crate::graph::AudioLabel;

use super::Builder;

impl Builder<'_> {
    /// `[label]` sous le panoramique `pan` ; telle quelle au centre.
    pub(super) fn panned(&mut self, pan: Pan, label: AudioLabel) -> AudioLabel {
        if pan.is_center() {
            return label;
        }
        let [left, right] = pan.gains().map(gain);
        let args = format!("stereo|c0={left}*c0|c1={right}*c1");
        self.audio_node("pan", [("args", args)], label)
    }
}

/// Le gain de `percent` centièmes, écrit comme un volume : `0.30`.
fn gain(percent: u16) -> String {
    format!("{}.{:02}", percent / 100, percent % 100)
}
