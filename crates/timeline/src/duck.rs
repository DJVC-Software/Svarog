//! Le ducking d'une piste (SV-414) : la musique qui baisse quand la voix
//! parle, comme le ducking de Premiere (Essential Sound) ou de `CapCut`.
//!
//! **Une enveloppe tirée de la timeline**, pas une écoute : pendant les
//! clips de la piste [`Duck::under`] qu'on entend, la piste ducked baisse
//! de [`Duck::depth`] décibels, puis revient. C'est exact et prévisible —
//! le même montage baisse aux mêmes instants — mais une pause au milieu
//! d'un clip de voix ne relève pas la musique.
//!
//! La profondeur est un entier de décibels, de 1 à 30 : sans ducking, la
//! piste n'en porte aucun (`Track::duck` vaut `None`).
//!
//! **Une seule baisse par défaut** (SV-474) : [`Duck::DEFAULT_DEPTH`] est
//! celle que posent `set_track` sans `depth` et la fenêtre, et celle que
//! le contrôle du mix exige (`MixThresholds::music_drop`). Deux valeurs
//! faisaient signaler `music_not_ducked` à un ducking posé par défaut.

use serde::{Deserialize, Serialize};

use crate::ids::TrackId;
use crate::level::Level;

/// La baisse d'un ducking, en décibels.
pub type Depth = Level<1, 30>;

/// Une piste qui baisse sous une autre.
///
/// ```
/// use svarog_timeline::{Duck, Level};
///
/// # fn main() -> Result<(), Box<dyn std::error::Error>> {
/// let duck: Duck = serde_json::from_str(r#"{ "under": 5, "depth": 12 }"#)?;
/// assert_eq!(duck.depth.value(), 12);
/// assert!(Level::<1, 30>::new(0).is_err());
/// # Ok(())
/// # }
/// ```
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
#[cfg_attr(feature = "schema", derive(schemars::JsonSchema))]
pub struct Duck {
    /// La piste qui parle : pendant ses clips, celle-ci baisse.
    pub under: TrackId,
    /// De combien elle baisse, en décibels.
    pub depth: Depth,
}

impl Duck {
    /// La baisse d'un ducking posé sans profondeur, et celle que le
    /// contrôle du mix exige par défaut : 9 dB.
    pub const DEFAULT_DEPTH: Depth = match Level::new(9) {
        Ok(depth) => depth,
        // 9 est entre 1 et 30.
        Err(_) => unreachable!(),
    };
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_duck_is_written_with_its_track_and_depth_and_read_back()
    -> Result<(), Box<dyn std::error::Error>> {
        let text = serde_json::json!({ "under": 5, "depth": 12 });
        let duck: Duck = serde_json::from_value(text.clone())?;
        assert_eq!(duck.depth.value(), 12);
        assert_eq!(serde_json::to_value(duck)?, text);
        assert!(serde_json::from_str::<Duck>(r#"{"under": 5, "depth": 31}"#).is_err());
        Ok(())
    }
}
