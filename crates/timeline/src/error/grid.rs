//! Règles de la grille et leur violation : ce qu'un instant doit à une
//! cadence.
//!
//! Un sous-enum de [`Error`](crate::Error), qui l'enveloppe par
//! [`Error::Grid`](crate::Error::Grid), comme les règles des liens ou celles
//! de la forme écrite : les trois règles se lisent ensemble — une cadence
//! nulle ne définit aucune trame, une conversion qui ne tombe pas juste se
//! refuse, une borne hors trame ne se rend pas —, et `error.rs` reste à sa
//! taille.

use crate::frame_rate::FrameRate;
use crate::timecode::Timecode;

/// Règle de la grille violée.
///
/// Les messages suivent ceux d'[`Error`](crate::Error) : en français, sans
/// point final, et la fraction exacte plutôt que la forme horaire.
///
/// ```
/// use svarog_timeline::{Error, GridError, Timecode};
/// assert_eq!(
///     Timecode::new(1, 0),
///     Err(Error::ZeroDenominator),
/// );
/// assert!(matches!(
///     Timecode::new(1, 48_000)
///         .and_then(|at| at.frames_at(svarog_timeline::FrameRate::FPS_25)),
///     Err(Error::Grid(GridError::Precision { .. })),
/// ));
/// ```
#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
pub enum GridError {
    /// Zéro trame par seconde ne définit aucune trame.
    #[error("cadence nulle")]
    ZeroFrameRate,
    /// La conversion vers une autre base ne tombe pas juste : aucune perte
    /// silencieuse (ADR 0003).
    #[error("{value:?} s n'est pas un multiple de {unit:?} s")]
    Precision {
        /// Instant à convertir.
        value: Timecode,
        /// Pas de la base cible : `1/den` pour
        /// [`Timecode::rescale`](crate::Timecode::rescale), la durée d'une
        /// trame pour [`Timecode::frames_at`](crate::Timecode::frames_at).
        unit: Timecode,
    },
    /// Une borne de clip ou de calque tombe entre deux trames : le rendu ne
    /// saurait pas où couper, et l'arrondi qu'il ferait s'ajouterait à celui
    /// des autres bornes (SV-266).
    ///
    /// Le refus porte la trame **contenante** et la cadence : sans elles,
    /// un agent qui n'a pas créé le projet ne connaît pas la grille et ne
    /// peut que tâtonner.
    #[error("{at:?} s hors trame : trame précédente {frame:?} s à {rate:?} i/s")]
    OffFrame {
        /// Instant refusé.
        at: Timecode,
        /// Début de la trame qui le contient, la réparation la plus proche
        /// qui ne rallonge pas le montage.
        frame: Timecode,
        /// Cadence de la timeline, celle qui définit la grille.
        rate: FrameRate,
    },
}
