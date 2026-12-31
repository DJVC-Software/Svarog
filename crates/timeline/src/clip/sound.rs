//! Un réglage du son d'un clip (SV-391) : son volume, l'un de ses deux
//! fondus, son panoramique (SV-413), ou ses effets (SV-414).
//!
//! Un réglage à la fois, comme ceux d'une piste : chacun est un pas
//! d'historique, et l'agent les demande un par un (`set_clip`).

use crate::clip::{Clip, ClipEffects};
use crate::pan::Pan;
use crate::timecode::Timecode;
use crate::volume::Volume;

/// Ce qu'un réglage du son d'un clip écrit.
///
/// ```
/// use svarog_timeline::{ClipSound, Timecode, Volume};
///
/// # fn main() -> Result<(), Box<dyn std::error::Error>> {
/// let lowered = ClipSound::Volume(Volume::new(50)?);
/// let fading = ClipSound::FadeIn(Timecode::new(1, 2)?);
/// assert_ne!(lowered, fading);
/// # Ok(())
/// # }
/// ```
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ClipSound {
    /// Le volume du clip.
    Volume(Volume),
    /// La durée de son fondu d'entrée, en temps de piste.
    FadeIn(Timecode),
    /// La durée de son fondu de sortie, en temps de piste.
    FadeOut(Timecode),
    /// Son panoramique.
    Pan(Pan),
    /// Ses effets, entiers.
    Effects(ClipEffects),
}

impl ClipSound {
    /// Le réglage de même nature que porte `clip` : ce qu'il faut lui
    /// rendre pour défaire celui-ci.
    pub(crate) const fn read(self, clip: &Clip) -> Self {
        match self {
            Self::Volume(_) => Self::Volume(clip.volume),
            Self::FadeIn(_) => Self::FadeIn(clip.fade_in),
            Self::FadeOut(_) => Self::FadeOut(clip.fade_out),
            Self::Pan(_) => Self::Pan(clip.pan),
            Self::Effects(_) => Self::Effects(clip.effects),
        }
    }

    /// `clip` avec ce réglage écrit, le reste tel quel.
    pub(crate) fn applied(self, clip: Clip) -> Clip {
        match self {
            Self::Volume(volume) => Clip { volume, ..clip },
            Self::FadeIn(fade_in) => Clip { fade_in, ..clip },
            Self::FadeOut(fade_out) => Clip { fade_out, ..clip },
            Self::Pan(pan) => Clip { pan, ..clip },
            Self::Effects(effects) => Clip { effects, ..clip },
        }
    }
}
