//! Règles des groupes de liens et leur violation : ce qu'un lien exige
//! de ses membres, ce qu'une opération propagée rend d'un membre qui
//! refuse, et ce que l'index des liens garde.
//!
//! Un sous-enum de [`Error`], qui l'enveloppe par [`Error::Link`] : les
//! règles d'un groupe se lisent ensemble, et `error.rs` reste à sa taille.

use crate::ids::{ClipId, LinkGroupId, TrackId};

use super::Error;

/// Règle d'un groupe de liens violée.
#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
pub enum LinkError {
    /// Un lien relie au moins deux clips : un clip seul n'a rien à suivre.
    /// Un identifiant donné deux fois compte pour un membre.
    #[error("lien de {found} clip(s) : au moins deux")]
    TooFewMembers {
        /// Membres distincts reçus.
        found: usize,
    },
    /// Un clip n'appartient qu'à un groupe : deux groupes se disputeraient
    /// ce qu'une opération sur lui propage.
    #[error("clip {clip:?} déjà lié dans le groupe {group:?}")]
    AlreadyLinked {
        /// Clip que le lien voulait prendre.
        clip: ClipId,
        /// Groupe qui le porte déjà.
        group: LinkGroupId,
    },
    /// Délier demande un clip lié : sans groupe, il n'y a rien à quitter.
    #[error("clip {clip:?} non lié")]
    NotLinked {
        /// Clip qu'aucun groupe ne porte.
        clip: ClipId,
    },
    /// Deux membres d'un groupe sont sur des pistes différentes : une
    /// opération propagée s'écrit une fois par piste, et deux membres sur
    /// la même piste s'y écriraient l'un sur l'autre.
    #[error("piste {track:?} : les clips liés {a:?} et {b:?} la partagent")]
    SameTrackLink {
        /// Piste que les deux membres partagent.
        track: TrackId,
        /// Premier membre sur la piste.
        a: ClipId,
        /// Second membre sur la même piste.
        b: ClipId,
    },
    /// Une opération sur un clip lié se propage à chaque membre de son
    /// groupe, jugé comme si elle le nommait : le refus d'un autre membre
    /// que le clip nommé arrive enveloppé, le membre nommé — son refus ne
    /// le fait pas toujours ([`Error::EmptyRange`], [`Error::Overflow`],
    /// [`Error::TransitionTooLong`]). Le clip nommé refuse tel quel, lié
    /// ou non.
    #[error("clip lié {member:?} : {source}")]
    LinkFailed {
        /// Membre du groupe qui a refusé l'opération propagée.
        member: ClipId,
        /// Son refus, tel que l'opération l'aurait rendu sur lui seul.
        source: Box<Error>,
    },
    /// Un identifiant désigne un seul groupe : un fichier n'en fait pas
    /// porter deux.
    #[error("groupe de liens {id:?} déjà présent")]
    DuplicateLinkGroup {
        /// Identifiant déjà porté par un groupe de la timeline.
        id: LinkGroupId,
    },
    /// L'index des liens reflète les groupes : chaque membre y désigne son
    /// groupe, et chaque entrée désigne un groupe qui porte ce membre.
    #[error("clip {clip:?} : l'index des liens et les groupes se contredisent")]
    LinkIndexMismatch {
        /// Clip que l'index et les groupes ne lient pas de la même façon.
        clip: ClipId,
    },
}

#[cfg(test)]
mod tests {
    use crate::error::Error;
    use crate::ids::IdGen;

    use super::*;

    #[test]
    fn a_link_error_reads_through_error_with_its_own_message() -> Result<(), Error> {
        let mut ids = IdGen::new();
        let clip: ClipId = ids.fresh()?;
        let group: LinkGroupId = ids.fresh()?;
        let track: TrackId = ids.fresh()?;
        let other: ClipId = ids.fresh()?;
        let wrapped: Error = LinkError::AlreadyLinked { clip, group }.into();
        assert_eq!(
            wrapped.to_string(),
            "clip ClipId(0) déjà lié dans le groupe LinkGroupId(1)"
        );
        assert_eq!(
            wrapped,
            Error::Link(LinkError::AlreadyLinked { clip, group }),
            "la variante enveloppe, elle ne traduit pas"
        );
        let messages = [
            LinkError::TooFewMembers { found: 1 }.to_string(),
            LinkError::NotLinked { clip }.to_string(),
            LinkError::SameTrackLink {
                track,
                a: clip,
                b: other,
            }
            .to_string(),
            LinkError::DuplicateLinkGroup { id: group }.to_string(),
            LinkError::LinkIndexMismatch { clip }.to_string(),
        ];
        assert_eq!(
            messages,
            [
                "lien de 1 clip(s) : au moins deux",
                "clip ClipId(0) non lié",
                "piste TrackId(2) : les clips liés ClipId(0) et ClipId(3) la partagent",
                "groupe de liens LinkGroupId(1) déjà présent",
                "clip ClipId(0) : l'index des liens et les groupes se contredisent",
            ]
        );
        Ok(())
    }

    #[test]
    fn link_failed_names_the_member_then_shows_its_refusal_which_is_its_source() -> Result<(), Error>
    {
        let mut ids = IdGen::new();
        let member: ClipId = ids.fresh()?;
        let track: TrackId = ids.fresh()?;
        let refusal = Error::TrackLocked { track };
        let failed = LinkError::LinkFailed {
            member,
            source: Box::new(refusal.clone()),
        };
        assert_eq!(
            failed.to_string(),
            "clip lié ClipId(0) : piste TrackId(1) verrouillée"
        );
        assert_eq!(
            std::error::Error::source(&failed).map(ToString::to_string),
            Some(refusal.to_string()),
            "le refus enveloppé est la source"
        );
        Ok(())
    }
}
