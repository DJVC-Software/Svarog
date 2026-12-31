//! Le calcul qu'un débordement nomme : l'opération et ses opérandes, pour
//! que le message dise ce qui est sorti de l'étendue de [`Timecode`].

use std::fmt;
use std::num::NonZeroU32;

use crate::frame_rate::FrameRate;
use crate::ratio::Ratio;
use crate::timecode::Timecode;

/// Calcul nommé par [`Error::Overflow`](crate::Error::Overflow).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Operation {
    /// [`Timecode::checked_add`].
    Add(Timecode, Timecode),
    /// [`Timecode::checked_sub`].
    Sub(Timecode, Timecode),
    /// [`Timecode::checked_mul`].
    Mul(Timecode, i64),
    /// [`Timecode::checked_div`].
    Div(Timecode, Ratio),
    /// [`Timecode::rescale`] ou [`Timecode::rescale_round`] vers `1/den`.
    Rescale(Timecode, NonZeroU32),
    /// [`Timecode::frames_at`].
    FramesAt(Timecode, FrameRate),
    /// [`Timecode::from_frames`].
    FromFrames(i64, FrameRate),
    /// [`Timecode::checked_mul_ratio`].
    MulRatio(Timecode, Ratio),
}

impl fmt::Display for Operation {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Add(left, right) => write!(f, "{left:?} + {right:?}"),
            Self::Sub(left, right) => write!(f, "{left:?} - {right:?}"),
            Self::Mul(time, factor) => write!(f, "{time:?} × {factor}"),
            Self::Div(time, by) => write!(f, "{time:?} ÷ {by:?}"),
            Self::Rescale(time, den) => write!(f, "{time:?} vers la base 1/{den}"),
            Self::FramesAt(time, rate) => write!(f, "trames de {time:?} à {rate:?} i/s"),
            Self::FromFrames(frame, rate) => write!(f, "trame {frame} à {rate:?} i/s"),
            Self::MulRatio(time, by) => write!(f, "{time:?} × {by:?}"),
        }
    }
}
