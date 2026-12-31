//! Les refus que la règle de chaque opération prévoit, tels que sa
//! documentation les donne, par famille comme `play` : tout autre refus
//! est une faute. Une opération refusée n'a rien écrit, ce que la
//! propriété vérifie à part.

use crate::error::{Error, HistoryError, LayerError, LinkError};
use crate::timeline::property::draws::{Cut, Draw, Dress, Removal, Reposition};

/// Un refus que la règle de `draw` prévoit.
pub(super) fn refusal_fits(draw: Draw, error: &Error) -> bool {
    match draw {
        // Poser scinde ou rogne ce qui est sous l'instant, et un fondu peut
        // ne plus tenir sur ce qui reste.
        Draw::Place(_) => matches!(error, Error::TransitionTooLong { .. }),
        Draw::Cut(cut) => cut_refusal_fits(cut, of_member(error)),
        Draw::Reposition(reposition) => reposition_refusal_fits(reposition, error),
        Draw::Removal(removal) => removal_refusal_fits(removal, error),
        Draw::Dress(dress) => dress_refusal_fits(dress, error),
        Draw::Undo => matches!(error, Error::History(HistoryError::NothingToUndo)),
        Draw::Redo => matches!(error, Error::History(HistoryError::NothingToRedo)),
    }
}

/// Le refus lui-même quand un autre membre que le clip nommé l'a rendu :
/// une scission, un rognage, un déplacement ou un glissement propagés
/// l'enveloppent, et sa règle est celle de l'opération.
fn of_member(error: &Error) -> &Error {
    match error {
        Error::Link(LinkError::LinkFailed { source, .. }) => source,
        other => other,
    }
}

fn cut_refusal_fits(cut: Cut, error: &Error) -> bool {
    match cut {
        Cut::Split { .. } => matches!(
            error,
            Error::NoClipAt { .. } | Error::AtBoundary { .. } | Error::TransitionTooLong { .. }
        ),
        Cut::Trim { ripple, .. } => trim_refusal_fits(ripple, error),
    }
}

/// Sans ripple, la borne étendue peut rencontrer un voisin ; avec, un
/// calque avancé peut en rattraper un autre.
fn trim_refusal_fits(ripple: bool, error: &Error) -> bool {
    match error {
        Error::EmptyRange { .. }
        | Error::SourceExhausted { .. }
        | Error::TransitionTooLong { .. } => true,
        Error::Collision { .. } => !ripple,
        Error::Layer(LayerError::LayerOverlap { .. }) => ripple,
        _ => false,
    }
}

/// Un slide ne se propage pas : un refus de membre y serait une faute.
fn reposition_refusal_fits(reposition: Reposition, error: &Error) -> bool {
    match reposition {
        Reposition::Move { .. } => matches!(
            of_member(error),
            Error::Collision { .. } | Error::Link(LinkError::SameTrackLink { .. })
        ),
        Reposition::Slip { .. } => matches!(of_member(error), Error::SourceExhausted { .. }),
        Reposition::Slide { .. } => matches!(
            error,
            Error::NoNeighbour { .. }
                | Error::EmptyRange { .. }
                | Error::SourceExhausted { .. }
                | Error::TransitionTooLong { .. }
        ),
    }
}

fn removal_refusal_fits(removal: Removal, error: &Error) -> bool {
    match removal {
        Removal::RippleDelete(_) => matches!(error, Error::Layer(LayerError::LayerOverlap { .. })),
        Removal::Lift { .. } => matches!(error, Error::TransitionTooLong { .. }),
        Removal::Extract { .. } => matches!(
            error,
            Error::TransitionTooLong { .. } | Error::Layer(LayerError::LayerOverlap { .. })
        ),
    }
}

fn dress_refusal_fits(dress: Dress, error: &Error) -> bool {
    match dress {
        Dress::Link(..) => matches!(error, Error::Link(LinkError::AlreadyLinked { .. })),
        Dress::Unlink(_) => false,
        Dress::AddLayer { .. } => matches!(error, Error::Layer(LayerError::LayerOverlap { .. })),
        Dress::SetTransition { .. } => matches!(error, Error::TransitionTooLong { .. }),
    }
}
