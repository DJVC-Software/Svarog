//! Ce que la bulle et le curseur disent d'un roll, d'un slip ou d'un
//! slide en cours (SV-482) : le geste, l'écart en trames, et s'il est
//! arrêté à une limite.
//!
//! **Un écart nul se dit aussi.** Le geste est pris dès l'appui : avant le
//! premier pixel, ou ramené à zéro par une limite, la bulle dit le geste
//! et « 0 image », et le relâchement ne propose rien.

use svarog_timeline::{Error, Timecode};

use super::Grip;
use super::reach::{Proposal, Pull};

/// Les trois gestes de précision à la souris.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Gesture {
    /// Le bord commun de deux clips : leur coupe se déplace.
    Roll,
    /// Le contenu du clip glisse, ses bords restent.
    Slip,
    /// Le clip coulisse entre ses voisins, qui s'ajustent.
    Slide,
}

/// Ce qu'un roll, un slip ou un slide montre pendant le glissé.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Readout {
    /// Le geste.
    pub gesture: Gesture,
    /// L'écart proposé, en trames du projet, vers la fin si positif.
    pub frames: i64,
    /// Vrai si l'écart demandé passe une limite, et que l'écart proposé
    /// s'y arrête.
    pub stopped: bool,
}

/// Ce que propose un écart de ces gestes : l'opération s'il y en a une, et
/// ce que la bulle en dit.
#[derive(Debug)]
pub(super) struct Glided {
    pub(super) proposal: Option<Proposal>,
    pub(super) readout: Readout,
}

impl Glided {
    /// Rien à proposer : la bulle dit seulement `readout`.
    pub(super) const fn still(readout: Readout) -> Self {
        Self {
            proposal: None,
            readout,
        }
    }
}

impl Readout {
    /// Ce que dit `gesture` d'un écart demandé puis proposé, `(asked,
    /// delta)`, compté en trames de `pull`.
    pub(super) fn of(
        gesture: Gesture,
        (asked, delta): (Timecode, Timecode),
        pull: &Pull,
    ) -> Result<Self, Error> {
        let frames = delta.frame_containing(pull.rate)?;
        Ok(Self {
            gesture,
            frames,
            stopped: asked != delta,
        })
    }

    /// `gesture` à l'appui, avant tout écart.
    pub(super) const fn at_rest(gesture: Gesture) -> Self {
        Self {
            gesture,
            frames: 0,
            stopped: false,
        }
    }
}

impl Grip {
    /// Ce que la bulle et le curseur disent du roll, du slip ou du slide
    /// en cours ; `None` pour tout autre geste, ou sans geste.
    #[must_use]
    pub fn readout(&self) -> Option<Readout> {
        self.held.as_ref()?.readout
    }
}
