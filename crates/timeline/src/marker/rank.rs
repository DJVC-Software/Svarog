//! Le rang d'un marqueur parmi ceux de son instant.
//!
//! L'ordre au même instant se voit : [`Markers::iter`] le suit, la page de
//! `timeline_inspect` le publie, et l'égalité de deux [`Markers`] le
//! compare. Le retour d'un retrait doit donc reposer le marqueur à son
//! rang, et non après les autres : ces deux écritures le portent, et
//! [`Markers::insert`] comme [`Markers::remove`] passent par elles.

use crate::error::Error;
use crate::ids::MarkerId;
use crate::marker::{Marker, Markers};

impl Markers {
    /// Pose `marker` au rang `rank` parmi les marqueurs de son instant,
    /// après le dernier si `rank` les dépasse.
    ///
    /// # Errors
    ///
    /// [`Error::DuplicateMarker`] si un marqueur porte déjà cet identifiant.
    pub(crate) fn insert_at(&mut self, marker: Marker, rank: usize) -> Result<(), Error> {
        if self.iter().any(|existing| existing.id == marker.id) {
            return Err(Error::DuplicateMarker { id: marker.id });
        }
        let group = self.by_position.entry(marker.at).or_default();
        group.insert(rank.min(group.len()), marker);
        Ok(())
    }

    /// Retire le marqueur `id` et le rend avec son rang parmi ceux de son
    /// instant ; `None` s'il n'y est pas.
    pub(crate) fn remove_ranked(&mut self, id: MarkerId) -> Option<(Marker, usize)> {
        let mut removed = None;
        // Recherche et retrait en une passe : un second accès par position
        // aurait un cas « instant absent » impossible, et pourtant à écrire.
        self.by_position.retain(|_, group| {
            if removed.is_none()
                && let Some(rank) = group.iter().position(|marker| marker.id == id)
            {
                removed = Some((group.remove(rank), rank));
            }
            // Un instant sans marqueur ne reste pas dans l'index.
            !group.is_empty()
        });
        removed
    }
}
