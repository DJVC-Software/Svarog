//! Les groupes de liens de la scène : quels clips un geste sur l'un fait
//! bouger ensemble (SV-242, SV-268).
//!
//! `move_clip`, `split` et `slide` propagent un geste à chaque membre du
//! groupe du clip, y compris sur une autre piste, et un refus sur un membre
//! n'écrit rien nulle part. Un aperçu qui n'animerait que le clip tiré
//! montrerait un clip quand le serveur en déplace deux. Le serveur nomme le
//! groupe de chaque clip, jamais les membres d'un groupe : l'index se fait
//! une fois, à l'assemblage, plutôt qu'en parcourant la scène à chaque
//! geste.

use std::collections::HashMap;

use super::{Block, Lane, LinkId, Scene};

/// Pour chaque groupe, le rang de la piste de chaque membre dans les
/// pistes de la scène, et son rang dans la rangée des clips de sa piste.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(super) struct Links(HashMap<LinkId, Vec<(usize, usize)>>);

impl Links {
    /// L'index des groupes que portent les clips de `lanes`, rangées
    /// triées : un rang pris avant le tri désignerait un autre clip.
    pub(super) fn index(lanes: &[Lane]) -> Self {
        let mut groups: HashMap<LinkId, Vec<(usize, usize)>> = HashMap::new();
        for (lane, each) in lanes.iter().enumerate() {
            for (clip, block) in each.clips.items().iter().enumerate() {
                if let Some(link) = &block.link {
                    groups.entry(link.clone()).or_default().push((lane, clip));
                }
            }
        }
        Self(groups)
    }
}

impl Scene {
    /// Les clips du groupe `group`, chacun avec sa piste : dans l'ordre
    /// d'empilement des pistes, puis par début. Aucun pour un groupe que la
    /// scène ne porte pas.
    pub fn linked(&self, group: &LinkId) -> impl Iterator<Item = (&Lane, &Block)> {
        let members = self.links.0.get(group).map_or(&[][..], Vec::as_slice);
        members.iter().filter_map(|&(lane, clip)| {
            let lane = self.lanes.get(lane)?;
            Some((lane, lane.clips.items().get(clip)?))
        })
    }
}
