//! Ce qu'une réparation a fait : chaque écriture de
//! [`Timeline::repair`](crate::Timeline::repair), nommée et située, pour
//! que l'appelant sache ce que la timeline a perdu.
//!
//! Une réparation rogne au plus court : elle retire de la timeline ce qui
//! ne peut pas y tenir, et rien de plus. Le rapport est la seule trace :
//! la timeline réparée ne garde rien de ce qu'elle était.

use std::fmt;

use crate::ids::{AnyId, ClipId, LinkGroupId, TrackId};
use crate::timecode::Timecode;

/// Une écriture de [`Timeline::repair`](crate::Timeline::repair).
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Repair {
    /// Le clip chevauchait ce qui jouait avant lui : rogné en tête jusqu'à
    /// `start`, la fin du dernier instant déjà occupé, sa source avancée
    /// d'autant à sa vitesse. Ce qu'il joue encore joue la même trame
    /// qu'avant.
    ClipTrimmed {
        /// Piste du clip.
        track: TrackId,
        /// Clip rogné.
        clip: ClipId,
        /// Son nouvel instant de début.
        start: Timecode,
    },
    /// Le clip était entièrement sous ce qui jouait avant lui : retiré,
    /// avec les transitions de ses coupes, et sorti de son groupe de
    /// liens.
    ClipRemoved {
        /// Piste du clip.
        track: TrackId,
        /// Clip retiré.
        clip: ClipId,
    },
    /// La transition débordait du plus court de ses deux clips : ramenée
    /// à `duration`, la durée de ce clip.
    TransitionShortened {
        /// Piste de la transition.
        track: TrackId,
        /// Coupe où elle est posée.
        at: Timecode,
        /// Sa nouvelle durée.
        duration: Timecode,
    },
    /// Aucune coupe sous la transition : retirée, il n'y avait rien à
    /// fondre.
    TransitionRemoved {
        /// Piste de la transition.
        track: TrackId,
        /// Instant où elle était posée.
        at: Timecode,
    },
    /// Le groupe nommait un clip absent, ou deux membres sur une piste, ou
    /// un clip retiré l'a laissé seul : dissous, ses membres ne suivent
    /// plus rien.
    LinkDissolved {
        /// Groupe dissous.
        group: LinkGroupId,
    },
    /// L'identifiant était porté sans avoir été servi : le générateur est
    /// relevé au-delà, il ne le servira jamais.
    GeneratorRaised {
        /// Identifiant que le générateur ne servira plus.
        past: AnyId,
    },
}

impl fmt::Display for Repair {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::ClipTrimmed { track, clip, start } => {
                write!(
                    f,
                    "piste {track:?} : clip {clip:?} rogné en tête à {start:?} s"
                )
            }
            Self::ClipRemoved { track, clip } => {
                write!(f, "piste {track:?} : clip {clip:?} retiré")
            }
            Self::TransitionShortened {
                track,
                at,
                duration,
            } => write!(
                f,
                "piste {track:?} : transition en {at:?} s ramenée à {duration:?} s"
            ),
            Self::TransitionRemoved { track, at } => {
                write!(f, "piste {track:?} : transition en {at:?} s retirée")
            }
            Self::LinkDissolved { group } => write!(f, "groupe de liens {group:?} dissous"),
            Self::GeneratorRaised { past } => {
                write!(f, "générateur relevé au-delà de {past}")
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use crate::error::Error;
    use crate::ids::IdGen;

    use super::*;

    #[test]
    fn a_repair_reads_as_one_sentence_saying_what_was_written() -> Result<(), Error> {
        let mut ids = IdGen::new();
        let track: TrackId = ids.fresh()?;
        let clip: ClipId = ids.fresh()?;
        let group: LinkGroupId = ids.fresh()?;
        let at = Timecode::new(2, 1)?;
        let half = Timecode::new(1, 2)?;
        let messages = [
            Repair::ClipTrimmed {
                track,
                clip,
                start: at,
            }
            .to_string(),
            Repair::ClipRemoved { track, clip }.to_string(),
            Repair::TransitionShortened {
                track,
                at,
                duration: half,
            }
            .to_string(),
            Repair::TransitionRemoved { track, at }.to_string(),
            Repair::LinkDissolved { group }.to_string(),
            Repair::GeneratorRaised { past: clip.into() }.to_string(),
        ];
        assert_eq!(
            messages,
            [
                "piste TrackId(0) : clip ClipId(1) rogné en tête à 2/1 s",
                "piste TrackId(0) : clip ClipId(1) retiré",
                "piste TrackId(0) : transition en 2/1 s ramenée à 1/2 s",
                "piste TrackId(0) : transition en 2/1 s retirée",
                "groupe de liens LinkGroupId(2) dissous",
                "générateur relevé au-delà de ClipId(1)",
            ]
        );
        Ok(())
    }
}
