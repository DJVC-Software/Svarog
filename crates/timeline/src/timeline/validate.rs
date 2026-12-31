//! Tout ce que la timeline viole, rapporté en entier : un constat sur un
//! état qui existe, pas un refus.
//!
//! `invariants` rend la première faute et sert de preuve aux opérations ;
//! ici, l'état vient d'un fichier lu sans ses règles (`serialize`,
//! [`Unvalidated`](crate::Unvalidated)), et l'appelant veut tout savoir
//! avant de décider — réparer (`repair`), montrer, refuser. Chaque piste
//! rapporte les siennes (`track/validate.rs`) ; la timeline juge ce qui
//! les traverse : la source de chaque clip dans son média, le média venant
//! d'un catalogue que l'appelant passe, les identifiants de calque portés
//! une fois, chaque groupe de liens sur des clips posés, chacun sur sa
//! piste, chaque borne de clip et de calque sur une trame (`frames`), et
//! chaque identifiant porté servi par le générateur (`carried`).
//! Ce que la lecture sans règles refuse encore — ce que la structure ne
//! peut pas porter — n'est jamais rapporté ici : il n'entre pas.

use std::collections::{BTreeMap, BTreeSet};

use crate::catalog::MediaCatalog;
use crate::ids::{ClipId, LayerId, TrackId};
use crate::timeline::Timeline;
use crate::track::Track;
use crate::violation::{Violation, ViolationKind};

mod carried;
// `pub(super)` : la réparation (`repair`) forge les mêmes JSON.
#[cfg(test)]
pub(super) mod tests;

impl Timeline {
    /// Tout ce que la timeline viole, piste par piste dans l'ordre
    /// d'empilement — chevauchements, transitions, calques, sources avant
    /// zéro, identifiants de calque portés deux fois — puis les groupes de
    /// liens et les identifiants que le générateur n'a pas servis. Rien
    /// n'est modifié.
    ///
    /// La fin de la source d'un clip ne se juge que contre la durée de son
    /// média, que la timeline ne porte pas : [`Timeline::validate_with`]
    /// la reçoit. Vide sur toute timeline construite par ses opérations.
    #[must_use]
    pub fn validate(&self) -> Vec<Violation> {
        self.violations(None)
    }

    /// [`Timeline::validate`], la source de chaque clip bornée en plus par
    /// la durée de son média au catalogue
    /// ([`ViolationKind::ClipOutOfMedia`]). Un clip dont le média n'y est
    /// pas n'est pas jugé sur sa fin : le catalogue est ce que l'appelant
    /// sait, et ce qu'il ne sait pas ne borne rien.
    #[must_use]
    pub fn validate_with(&self, catalog: &MediaCatalog) -> Vec<Violation> {
        self.violations(Some(catalog))
    }

    fn violations(&self, catalog: Option<&MediaCatalog>) -> Vec<Violation> {
        let mut found = Vec::new();
        let mut layers = BTreeSet::new();
        for track in &self.tracks {
            track.violations(&mut found);
            media_violations(track, catalog, &mut found);
            duplicate_layers(track, &mut layers, &mut found);
        }
        self.frame_violations(&mut found);
        self.link_violations(&mut found);
        self.generator_violations(&mut found);
        found
    }

    /// [`ViolationKind::BrokenLink`] pour chaque membre d'un groupe que
    /// l'index ne place pas, et pour chaque membre posé sur la piste d'un
    /// membre déjà vu, avec lui.
    pub(super) fn link_violations(&self, into: &mut Vec<Violation>) {
        for group in self.links.iter() {
            let kind = ViolationKind::BrokenLink { group: group.id() };
            let mut tracks: BTreeMap<TrackId, ClipId> = BTreeMap::new();
            for &clip in group.members() {
                let Some(placement) = self.index.get(clip) else {
                    into.push(Violation {
                        track: None,
                        clips: vec![clip],
                        kind: kind.clone(),
                    });
                    continue;
                };
                if let Some(&first) = tracks.get(&placement.track) {
                    into.push(Violation {
                        track: Some(placement.track),
                        clips: vec![first, clip],
                        kind: kind.clone(),
                    });
                }
                tracks.entry(placement.track).or_insert(clip);
            }
        }
    }
}

/// [`ViolationKind::ClipOutOfMedia`] pour chaque clip de `track` dont la
/// source commence avant zéro ou, si `catalog` donne son média, finit
/// après sa durée : la règle de [`Clip::new`](crate::Clip::new), lue sur
/// un clip posé.
fn media_violations(track: &Track, catalog: Option<&MediaCatalog>, into: &mut Vec<Violation>) {
    for clip in track.clips().values() {
        let media = catalog.and_then(|catalog| catalog.get(clip.media));
        let after_media = media.is_some_and(|media| media.duration < clip.source.end());
        if clip.source.start().num() < 0 || after_media {
            into.push(Violation {
                track: Some(track.id()),
                clips: vec![clip.id],
                kind: ViolationKind::ClipOutOfMedia { media: clip.media },
            });
        }
    }
}

/// [`ViolationKind::DuplicateLayerId`] pour chaque calque de `track` dont
/// l'identifiant est déjà dans `seen`, sur cette piste ou sur une autre.
fn duplicate_layers(track: &Track, seen: &mut BTreeSet<LayerId>, into: &mut Vec<Violation>) {
    for layer in track.layers() {
        if !seen.insert(layer.id) {
            into.push(Violation {
                track: Some(track.id()),
                clips: Vec::new(),
                kind: ViolationKind::DuplicateLayerId { id: layer.id },
            });
        }
    }
}
