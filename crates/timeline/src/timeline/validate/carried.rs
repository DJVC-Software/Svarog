//! Chaque identifiant que la timeline porte, situé : ce que le générateur
//! doit avoir servi.
//!
//! Le générateur s'écrit par son prochain identifiant (`ids.rs`) ; un
//! fichier retouché peut porter un identifiant au-delà, que `fresh`
//! resservirait. La liste sert deux fois : `validate` rapporte chaque
//! identifiant non servi, `repair` relève le générateur au-delà de chacun.

use crate::ids::{AnyId, ClipId, TrackId};
use crate::timeline::Timeline;
use crate::violation::{Violation, ViolationKind};

/// Un identifiant porté, situé comme une violation le serait : la piste
/// qui le porte, le clip qu'il nomme ou dont il est le média.
pub(crate) struct Carried {
    pub(crate) id: AnyId,
    pub(crate) track: Option<TrackId>,
    pub(crate) clips: Vec<ClipId>,
}

impl Timeline {
    /// Tout identifiant porté, dans l'ordre de la forme écrite : chaque
    /// piste, ses clips et leurs médias, ses calques ; puis les marqueurs,
    /// les régions, les groupes de liens — un groupe nomme ses membres,
    /// dont les identifiants sont ceux des clips posés.
    pub(crate) fn carried_ids(&self) -> Vec<Carried> {
        let mut carried = Vec::new();
        for track in &self.tracks {
            let on_track = |id: AnyId, clips: Vec<ClipId>| Carried {
                id,
                track: Some(track.id()),
                clips,
            };
            carried.push(on_track(track.id().into(), Vec::new()));
            for clip in track.clips().values() {
                carried.push(on_track(clip.id.into(), vec![clip.id]));
                carried.push(on_track(clip.media.into(), vec![clip.id]));
            }
            carried.extend(
                track
                    .layers()
                    .map(|layer| on_track(layer.id.into(), Vec::new())),
            );
        }
        let outside = |id: AnyId, clips: Vec<ClipId>| Carried {
            id,
            track: None,
            clips,
        };
        carried.extend(
            self.markers
                .iter()
                .map(|marker| outside(marker.id.into(), Vec::new())),
        );
        carried.extend(
            self.regions
                .iter()
                .map(|region| outside(region.id.into(), Vec::new())),
        );
        carried.extend(self.links.iter().map(|group| {
            let members = group.members().iter().copied().collect();
            outside(group.id().into(), members)
        }));
        carried
    }

    /// [`ViolationKind::IdAboveGenerator`] pour chaque identifiant porté
    /// que le générateur n'a pas servi.
    pub(super) fn generator_violations(&self, into: &mut Vec<Violation>) {
        for carried in self.carried_ids() {
            if !self.ids.has_served(carried.id) {
                into.push(Violation {
                    track: carried.track,
                    clips: carried.clips,
                    kind: ViolationKind::IdAboveGenerator { id: carried.id },
                });
            }
        }
    }
}
