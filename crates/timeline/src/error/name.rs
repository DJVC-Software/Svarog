//! Les règles d'une piste désignée par son nom (SV-430) : un nom n'est
//! pas un identifiant, rien n'empêche deux pistes de le porter, ni aucune.
//!
//! Un sous-enum de [`Error`](crate::Error), qui l'enveloppe par [`Error::Name`](crate::Error::Name) : ces
//! deux règles se lisent ensemble, et `error.rs` reste à sa taille.

use crate::ids::TrackId;

/// Un nom de piste qui ne désigne pas exactement une piste.
#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
pub enum NameError {
    /// Aucune piste ne porte ce nom, à la casse et aux espaces près.
    #[error("aucune piste nommée « {name} »")]
    UnknownTrackName {
        /// Le nom cherché.
        name: String,
    },
    /// Plusieurs pistes portent ce nom : le choix serait arbitraire.
    #[error("{} pistes nommées « {name} » : {tracks:?}", tracks.len())]
    AmbiguousTrackName {
        /// Le nom cherché.
        name: String,
        /// Les pistes qui le portent, dans l'ordre d'empilement.
        tracks: Vec<TrackId>,
    },
}
