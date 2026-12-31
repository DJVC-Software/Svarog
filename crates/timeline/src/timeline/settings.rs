//! Les réglages d'une timeline : base de temps, cadence, résolution, validés
//! à la construction et à la relecture.

use std::num::NonZeroU32;

use serde::{Deserialize, Serialize};

use crate::error::Error;
use crate::frame_rate::FrameRate;

/// Réglages d'une timeline : base de temps, cadence, résolution.
///
/// Fixés à la construction ; aucune règle ne les lie encore aux clips. Les
/// champs sont privés : une résolution nulle ne se construit pas, même
/// depuis un fichier, où les trois champs s'écrivent sous leur nom.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(
    try_from = "crate::timeline::settings::Stored",
    into = "crate::timeline::settings::Stored"
)]
#[cfg_attr(feature = "schema", derive(schemars::JsonSchema))]
pub struct TimelineSettings {
    time_base: NonZeroU32,
    frame_rate: FrameRate,
    resolution: (u32, u32),
}

impl TimelineSettings {
    /// Valide les réglages : `resolution` est une largeur et une hauteur en
    /// pixels, toutes deux non nulles.
    ///
    /// # Errors
    ///
    /// [`Error::ZeroResolution`] si l'une des deux dimensions vaut zéro.
    pub fn new(
        time_base: NonZeroU32,
        frame_rate: FrameRate,
        resolution: (u32, u32),
    ) -> Result<Self, Error> {
        if resolution.0 == 0 || resolution.1 == 0 {
            return Err(Error::ZeroResolution {
                width: resolution.0,
                height: resolution.1,
            });
        }
        Ok(Self {
            time_base,
            frame_rate,
            resolution,
        })
    }

    /// Base de temps en ticks par seconde, par exemple 48 000 pour aligner
    /// audio et vidéo.
    #[must_use]
    pub const fn time_base(&self) -> NonZeroU32 {
        self.time_base
    }

    /// Cadence de sortie.
    #[must_use]
    pub const fn frame_rate(&self) -> FrameRate {
        self.frame_rate
    }

    /// Largeur et hauteur de l'image de sortie, en pixels.
    #[must_use]
    pub const fn resolution(&self) -> (u32, u32) {
        self.resolution
    }
}

/// Ce qui s'écrit des réglages : leurs trois champs, sous le nom du type.
/// `serde` refuse lui-même une base de temps nulle (`NonZeroU32`) ; la
/// résolution est jugée par [`TimelineSettings::new`].
#[derive(Serialize, Deserialize)]
#[serde(rename = "TimelineSettings", deny_unknown_fields)]
#[cfg_attr(feature = "schema", derive(schemars::JsonSchema))]
pub(super) struct Stored {
    time_base: NonZeroU32,
    frame_rate: FrameRate,
    #[cfg_attr(feature = "schema", schemars(with = "crate::schema::Resolution"))]
    resolution: (u32, u32),
}

impl From<TimelineSettings> for Stored {
    fn from(settings: TimelineSettings) -> Self {
        Self {
            time_base: settings.time_base,
            frame_rate: settings.frame_rate,
            resolution: settings.resolution,
        }
    }
}

impl TryFrom<Stored> for TimelineSettings {
    type Error = Error;

    fn try_from(stored: Stored) -> Result<Self, Error> {
        Self::new(stored.time_base, stored.frame_rate, stored.resolution)
    }
}

#[cfg(test)]
mod tests {
    use std::error::Error as StdError;

    use super::*;

    fn settings() -> Result<TimelineSettings, Error> {
        let base = NonZeroU32::new(48_000).ok_or(Error::ZeroDenominator)?;
        TimelineSettings::new(base, FrameRate::FPS_25, (1_920, 1_080))
    }

    #[test]
    fn a_zero_dimension_is_refused() -> Result<(), Error> {
        let base = NonZeroU32::new(48_000).ok_or(Error::ZeroDenominator)?;
        let refused = TimelineSettings::new(base, FrameRate::FPS_25, (0, 1_080));
        assert_eq!(
            refused,
            Err(Error::ZeroResolution {
                width: 0,
                height: 1_080
            })
        );
        Ok(())
    }

    #[test]
    fn json_names_the_three_fields_and_round_trips() -> Result<(), Box<dyn StdError>> {
        let json = serde_json::to_string(&settings()?)?;
        assert_eq!(
            json,
            r#"{"time_base":48000,"frame_rate":"25/1","resolution":[1920,1080]}"#
        );
        assert_eq!(
            serde_json::from_str::<TimelineSettings>(&json)?,
            settings()?
        );
        Ok(())
    }

    #[test]
    fn json_refuses_a_zero_time_base_a_zero_dimension_and_an_unknown_field() {
        let refused = |json: &str| {
            serde_json::from_str::<TimelineSettings>(json).map_err(|error| error.to_string())
        };
        assert!(
            refused(r#"{"time_base":0,"frame_rate":"25/1","resolution":[1920,1080]}"#)
                .is_err_and(|message| message.starts_with("invalid value: integer `0`")),
            "la base nulle est refusée par le type, avant toute règle"
        );
        assert_eq!(
            refused(r#"{"time_base":48000,"frame_rate":"25/1","resolution":[1920,0]}"#),
            Err("résolution nulle : 1920x0".to_owned())
        );
        assert!(
            refused(
                r#"{"time_base":48000,"frame_rate":"25/1","resolution":[1920,1080],"hdr":true}"#
            )
            .is_err_and(|message| message.starts_with("unknown field `hdr`"))
        );
    }
}
