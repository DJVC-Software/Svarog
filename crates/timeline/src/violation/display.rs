//! La phrase d'un constat : où il se place, puis ce qu'il dit.
//!
//! Un [`Violation`] porte des identifiants ; ce module seul décide de la
//! forme française qui les enchaîne, comme `Error` le fait par
//! `thiserror`. Le type et sa phrase se relisent séparément.

use std::fmt;

use crate::ids::ClipId;

use super::{Violation, ViolationKind};

impl Violation {
    /// Où le constat se place, avant qu'il ne se dise : la piste, puis le
    /// calque quand c'est une borne de calque qui est en cause — là où
    /// les autres constats de calque le nomment dans leur phrase, celui
    /// de la trame porte la même borne pour un clip et pour un calque et
    /// ne peut la nommer qu'ici.
    fn situated(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        if let Some(track) = self.track {
            write!(f, "piste {track:?} : ")?;
        }
        if let ViolationKind::OffFrame {
            layer: Some(layer), ..
        } = &self.kind
        {
            write!(f, "calque {layer:?} : ")?;
        }
        Ok(())
    }
}

impl fmt::Display for Violation {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        self.situated(f)?;
        let clips = named(&self.clips);
        match &self.kind {
            ViolationKind::Overlap => write!(f, "les clips {clips} se chevauchent"),
            ViolationKind::LayerOverlap { a, b } => {
                write!(f, "les calques {a:?} et {b:?} se chevauchent")
            }
            ViolationKind::ClipOutOfMedia { media } => {
                write!(f, "clip {clips} : la source sort du média {media:?}")
            }
            ViolationKind::TransitionTooLong { at, max } => {
                write!(f, "transition en {at:?} s : durée au plus {max:?} s")
            }
            ViolationKind::TransitionWithoutCut { at } => {
                write!(f, "transition en {at:?} s sans coupe")
            }
            ViolationKind::BrokenLink { group } if self.track.is_some() => {
                write!(
                    f,
                    "groupe de liens {group:?} : les membres {clips} la partagent"
                )
            }
            ViolationKind::BrokenLink { group } => {
                write!(f, "groupe de liens {group:?} : membre {clips} absent")
            }
            ViolationKind::IdAboveGenerator { id } => {
                write!(f, "identifiant {id} jamais servi par le générateur")
            }
            ViolationKind::DuplicateLayerId { id } => write!(f, "calque {id:?} porté deux fois"),
            ViolationKind::OffFrame {
                at, frame, rate, ..
            } => write!(
                f,
                "{at:?} s hors trame : trame précédente {frame:?} s à {rate:?} i/s"
            ),
        }
    }
}

/// `ClipId(1) et ClipId(3)` : les clips nommés, dans l'ordre du rapport.
fn named(clips: &[ClipId]) -> String {
    clips
        .iter()
        .map(|clip| format!("{clip:?}"))
        .collect::<Vec<_>>()
        .join(" et ")
}

#[cfg(test)]
mod tests {
    use crate::error::Error;
    use crate::frame_rate::FrameRate;
    use crate::ids::{IdGen, LayerId, LinkGroupId, MediaId, TrackId};
    use crate::timecode::Timecode;

    use super::*;

    type TestResult = Result<(), Error>;

    fn message(track: Option<TrackId>, clips: &[ClipId], kind: ViolationKind) -> String {
        Violation {
            track,
            clips: clips.to_vec(),
            kind,
        }
        .to_string()
    }

    /// Une borne hors trame à 25 i/s, portée ou non par un calque.
    fn off(layer: Option<LayerId>) -> Result<ViolationKind, Error> {
        Ok(ViolationKind::OffFrame {
            at: Timecode::new(41, 20)?,
            frame: Timecode::new(51, 25)?,
            rate: FrameRate::FPS_25,
            layer,
        })
    }

    /// Une piste, deux clips, un groupe, un calque, un média : `0` à `5`.
    fn named() -> Result<(TrackId, [ClipId; 2], LinkGroupId, LayerId, MediaId), Error> {
        let mut ids = IdGen::new();
        let track = ids.fresh()?;
        let clips = [ids.fresh()?, ids.fresh()?];
        Ok((track, clips, ids.fresh()?, ids.fresh()?, ids.fresh()?))
    }

    #[test]
    fn a_violation_on_a_track_reads_as_one_sentence_naming_it_and_its_clips() -> TestResult {
        let (track, [a, b], group, layer, media) = named()?;
        let at = Timecode::new(2, 1)?;
        let on = |clips: &[ClipId], kind| message(Some(track), clips, kind);
        assert_eq!(
            on(&[a, b], ViolationKind::Overlap),
            "piste TrackId(0) : les clips ClipId(1) et ClipId(2) se chevauchent"
        );
        assert_eq!(
            on(&[], ViolationKind::LayerOverlap { a: layer, b: layer }),
            "piste TrackId(0) : les calques LayerId(4) et LayerId(4) se chevauchent"
        );
        assert_eq!(
            on(&[a], ViolationKind::ClipOutOfMedia { media }),
            "piste TrackId(0) : clip ClipId(1) : la source sort du média MediaId(5)"
        );
        let max = Timecode::new(1, 2)?;
        assert_eq!(
            on(&[a, b], ViolationKind::TransitionTooLong { at, max }),
            "piste TrackId(0) : transition en 2/1 s : durée au plus 1/2 s"
        );
        assert_eq!(
            on(&[], ViolationKind::TransitionWithoutCut { at }),
            "piste TrackId(0) : transition en 2/1 s sans coupe"
        );
        assert_eq!(
            on(&[a, b], ViolationKind::BrokenLink { group }),
            "piste TrackId(0) : groupe de liens LinkGroupId(3) : les membres ClipId(1) et \
             ClipId(2) la partagent"
        );
        assert_eq!(
            on(&[], ViolationKind::DuplicateLayerId { id: layer }),
            "piste TrackId(0) : calque LayerId(4) porté deux fois"
        );
        Ok(())
    }

    #[test]
    fn a_violation_outside_the_tracks_names_no_track() -> TestResult {
        let (_, [_, b], group, ..) = named()?;
        assert_eq!(
            message(None, &[b], ViolationKind::BrokenLink { group }),
            "groupe de liens LinkGroupId(3) : membre ClipId(2) absent"
        );
        let id = group.into();
        assert_eq!(
            message(None, &[], ViolationKind::IdAboveGenerator { id }),
            "identifiant LinkGroupId(3) jamais servi par le générateur"
        );
        Ok(())
    }

    /// Le constat de la trame porte **la cadence**, et **le calque** quand
    /// la borne est celle d'un calque.
    ///
    /// La cadence : c'est le chemin du projet écrit avant SV-266, celui
    /// que l'agent a à réparer, et rien d'autre ne publie la grille — à
    /// 30000/1001 elle ne se déduit pas de `frame` seul, la fraction se
    /// réduisant. Le calque : sans lui, l'agent sait qu'une borne est à
    /// déplacer sans savoir laquelle.
    #[test]
    fn an_off_frame_bound_names_its_grid_and_its_layer() -> TestResult {
        let (track, [a, _], _, layer, _) = named()?;
        assert_eq!(
            message(Some(track), &[a], off(None)?),
            "piste TrackId(0) : 41/20 s hors trame : trame précédente 51/25 s à 25/1 i/s"
        );
        assert_eq!(
            message(Some(track), &[], off(Some(layer))?),
            "piste TrackId(0) : calque LayerId(4) : 41/20 s hors trame : \
             trame précédente 51/25 s à 25/1 i/s"
        );
        Ok(())
    }
}
