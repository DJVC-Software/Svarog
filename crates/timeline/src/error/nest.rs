//! Les règles d'un bloc imbriqué (SV-525, ADR 0023) : ce qu'une sélection
//! doit être pour devenir un bloc, et ce qu'un bloc doit être pour rendre
//! ses clips.
//!
//! Un sous-enum de [`Error`](super::Error), qui l'enveloppe par
//! [`Error::Nest`](super::Error::Nest), comme [`LinkError`](super::LinkError) :
//! `error.rs` reste à sa taille, et la table des codes du serveur MCP en
//! fait un bras.

use crate::ids::{ClipId, LinkGroupId, MediaId, TrackId};

/// Règle d'un bloc imbriqué violée.
#[derive(Debug, Clone, Copy, PartialEq, Eq, thiserror::Error)]
pub enum NestError {
    /// Un bloc se fait d'au moins un clip.
    #[error("imbriquer demande au moins un clip")]
    Empty,
    /// Un bloc a une image : c'est un clip vidéo de la piste où il se pose.
    /// Un bloc de son seul attend SV-526.
    #[error("aucun clip vidéo choisi : un bloc a une image")]
    NoPicture,
    /// Seuls les clips des pistes vidéo et son entrent dans un bloc ; les
    /// calques d'une piste de titres attendent SV-526.
    #[error("piste {track:?} : seuls les clips vidéo et son s'imbriquent")]
    WrongKind {
        /// La piste d'un clip choisi.
        track: TrackId,
    },
    /// Une transition posée sur une coupe d'un clip choisi serait perdue :
    /// le bloc n'en porte pas encore (SV-526).
    #[error("clip {clip:?} : une transition touche sa coupe")]
    Transition {
        /// Le clip dont une coupe porte une transition.
        clip: ClipId,
    },
    /// Un groupe de liens entre tout entier dans le bloc, ou pas du tout :
    /// un membre laissé dehors ne suivrait plus rien.
    #[error("clip {clip:?} : son groupe {group:?} a un membre hors de la sélection")]
    SplitsLink {
        /// Le clip choisi dont le groupe est coupé.
        clip: ClipId,
        /// Son groupe.
        group: LinkGroupId,
    },
    /// La sélection a changé entre le plan du bloc et sa pose.
    #[error("la sélection a changé depuis le plan du bloc")]
    Stale,
    /// Désimbriquer rend les clips à leur temps : un bloc accéléré,
    /// ralenti, inversé ou figé n'a pas le même, et SV-526 le portera.
    #[error("bloc {clip:?} accéléré, inversé ou figé : ses clips n'auraient plus son temps")]
    Retimed {
        /// Le bloc.
        clip: ClipId,
    },
    /// Éditer un bloc (SV-526) nomme un média que le projet garde en
    /// bloc imbriqué ; celui-là n'en est pas un.
    #[error("média {media:?} : ce n'est pas un bloc imbriqué")]
    NotABlock {
        /// Le média nommé.
        media: MediaId,
    },
}
