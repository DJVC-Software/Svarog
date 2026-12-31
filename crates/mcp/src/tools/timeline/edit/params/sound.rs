//! Le son d'un clip réglé à la pose (SV-441) : `volume`, `fade_in` et
//! `fade_out` de `insert` et `overwrite`, sous les noms et la règle de
//! `set_clip`.
//!
//! Sans eux, régler le clip qu'on pose demande un second appel, et ce
//! second appel son identifiant, que seule la réponse du premier donne :
//! un lot ne peut pas nommer ce qu'il crée. La règle des fondus reste au
//! domaine, jugée quand le clip entre sur sa piste (`fades_too_long`).

use svarog_timeline::{Clip, Timecode, Volume};

use crate::error::ToolError;
use crate::tools::time;

use super::scalar::volume;

/// Le son demandé pour un clip neuf ; `None` laisse le défaut du clip.
#[derive(Default)]
pub(in crate::tools::timeline::edit) struct Sound {
    /// Volume du clip.
    volume: Option<Volume>,
    /// Fondu d'entrée.
    fade_in: Option<Timecode>,
    /// Fondu de sortie.
    fade_out: Option<Timecode>,
}

impl Sound {
    /// Le son qu'écrivent les trois champs d'un appel.
    ///
    /// # Errors
    ///
    /// `invalid_volume` sur un volume hors bornes ; `invalid_time` sur un
    /// fondu mal écrit.
    pub(in crate::tools::timeline::edit) fn read(
        volume_percent: Option<u16>,
        fade_in: Option<&str>,
        fade_out: Option<&str>,
    ) -> Result<Self, ToolError> {
        let fade = |text: Option<&str>, name| text.map(|t| time::read(t, name)).transpose();
        Ok(Self {
            volume: volume_percent.map(volume).transpose()?,
            fade_in: fade(fade_in, "fade_in")?,
            fade_out: fade(fade_out, "fade_out")?,
        })
    }

    /// Pose ce son sur `clip`, avant qu'il n'entre sur sa piste.
    pub(in crate::tools::timeline::edit) fn apply(&self, clip: &mut Clip) {
        if let Some(volume) = self.volume {
            clip.volume = volume;
        }
        if let Some(fade_in) = self.fade_in {
            clip.fade_in = fade_in;
        }
        if let Some(fade_out) = self.fade_out {
            clip.fade_out = fade_out;
        }
    }
}
