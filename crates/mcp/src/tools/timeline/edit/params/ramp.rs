//! Le préréglage de vitesse variable de `set_clip` (SV-428), tel que
//! l'agent l'écrit.

use rmcp::schemars;
use serde::Deserialize;
use svarog_timeline::SpeedRamp;

/// Une rampe de vitesse, relative à la vitesse du clip.
#[derive(Debug, Clone, Copy, Deserialize, schemars::JsonSchema)]
#[serde(rename_all = "snake_case")]
pub(in crate::tools::timeline::edit) enum RampName {
    /// Lent puis rapide : ½, ¾, 1, 1½ puis 2 fois la vitesse du clip.
    Rising,
    /// Rapide puis lent : 2, 1½, 1, ¾ puis ½.
    Falling,
    /// Lent, rapide, lent : ½, 1, 2, 1 puis ½.
    Montage,
}

impl RampName {
    /// Le préréglage du domaine.
    pub(in crate::tools::timeline::edit) const fn ramp(self) -> SpeedRamp {
        match self {
            Self::Rising => SpeedRamp::Rising,
            Self::Falling => SpeedRamp::Falling,
            Self::Montage => SpeedRamp::Montage,
        }
    }
}
