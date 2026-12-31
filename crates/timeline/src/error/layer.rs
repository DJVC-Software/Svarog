//! Règles d'un calque texte parmi les autres : la place qu'il prend sur sa
//! piste, et l'identifiant qui le désigne.
//!
//! Un sous-enum de [`Error`](crate::Error), qui l'enveloppe par
//! [`Error::Layer`](crate::Error::Layer), comme les règles des liens.
//! Découpé quand `UnknownLayer` est arrivé (SV-145) : `error.rs` touchait
//! ses trois cents lignes, et les `match` sans joker qui suivent
//! [`Error`](crate::Error) — les identifiants de ses messages
//! (`error/tests.rs`), les codes et les détails du serveur MCP — leurs
//! quarante. Les deux règles y gardent leur nom, donc leur code.

use crate::ids::{LayerId, TrackId};

/// Règle d'un calque texte violée, sur sa piste ou par son identifiant.
#[derive(Debug, Clone, Copy, PartialEq, Eq, thiserror::Error)]
pub enum LayerError {
    /// Deux calques d'une même piste partagent un instant : une piste
    /// affiche un titre à la fois.
    #[error("piste {track:?} : les calques {a:?} et {b:?} se chevauchent")]
    LayerOverlap {
        /// Piste qui porte les deux calques.
        track: TrackId,
        /// Calque déjà en place.
        a: LayerId,
        /// Calque qui empiète sur `a`.
        b: LayerId,
    },
    /// Une écriture désigne un calque par son identifiant : aucune piste
    /// ne le porte, il n'y a rien à modifier.
    #[error("calque {layer:?} inconnu")]
    UnknownLayer {
        /// Identifiant qu'aucun calque posé ne porte.
        layer: LayerId,
    },
}
