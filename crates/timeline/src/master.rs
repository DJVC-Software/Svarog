//! Le master du projet (SV-475) : la sonie intégrée que l'export vise et
//! le plafond de crête vraie que son limiteur tient.
//!
//! **Aucune cible par défaut** : un projet sans master s'exporte comme
//! avant, et son fichier ne change pas d'un octet — le champ se tait
//! quand il est vide.
//!
//! **Des dixièmes entiers**, comme la mesure les lit (`media/loudness.rs`)
//! et comme le contrôle du mix les compare (`mix_check.rs`) : `-140` pour
//! −14 LUFS, `-10` pour −1 dBTP. La valeur se compare et se relit à
//! l'identique.
//!
//! Le master ne mélange rien : le rendu mesure le mix, en tire un gain et
//! pose son limiteur (`render/ffmpeg/master.rs`) ; la fenêtre fait
//! entendre le même gain en lecture.

use serde::{Deserialize, Serialize};

/// La plus basse cible admise, en dixièmes de LUFS : −40.
const LUFS_MIN: i32 = -400;
/// La plus haute : −5. Au-delà, le limiteur écraserait tout le mix.
const LUFS_MAX: i32 = -50;
/// Le plus bas plafond, en dixièmes de dBTP : −20.
const PEAK_MIN: i32 = -200;
/// Le plus haut : 0 dBTP, la pleine échelle.
const PEAK_MAX: i32 = 0;

/// La cible de sonie et le plafond de crête du master, chacun facultatif.
///
/// ```
/// use svarog_timeline::Master;
///
/// let network = Master::new(Some(-140), Some(-10))?;
/// assert_eq!((network.lufs(), network.true_peak()), (Some(-140), Some(-10)));
/// assert!(Master::OFF.is_off());
/// assert!(Master::new(Some(-20), None).is_err());
/// # Ok::<(), svarog_timeline::MasterError>(())
/// ```
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Default, Serialize, Deserialize)]
#[serde(try_from = "Stored", into = "Stored")]
#[cfg_attr(
    feature = "schema",
    derive(schemars::JsonSchema),
    schemars(with = "Stored")
)]
pub struct Master {
    lufs: Option<i32>,
    true_peak: Option<i32>,
}

/// Une cible ou un plafond hors de ses bornes.
#[derive(Debug, Clone, Copy, PartialEq, Eq, thiserror::Error)]
#[error("{what} {value} dixièmes hors de {min} à {max}")]
pub struct MasterError {
    /// `lufs` ou `true_peak`.
    pub what: &'static str,
    /// La valeur refusée, en dixièmes.
    pub value: i32,
    /// La plus petite admise.
    pub min: i32,
    /// La plus grande admise.
    pub max: i32,
}

impl Master {
    /// Ni cible ni plafond : le master d'un projet neuf.
    pub const OFF: Self = Self {
        lufs: None,
        true_peak: None,
    };

    /// La cible `lufs` et le plafond `true_peak`, en dixièmes.
    ///
    /// # Errors
    ///
    /// [`MasterError`] pour une cible hors de −40 à −5 LUFS, ou un
    /// plafond hors de −20 à 0 dBTP.
    pub const fn new(lufs: Option<i32>, true_peak: Option<i32>) -> Result<Self, MasterError> {
        if let Some(value) = lufs
            && (value < LUFS_MIN || value > LUFS_MAX)
        {
            return Err(refused("lufs", value, (LUFS_MIN, LUFS_MAX)));
        }
        if let Some(value) = true_peak
            && (value < PEAK_MIN || value > PEAK_MAX)
        {
            return Err(refused("true_peak", value, (PEAK_MIN, PEAK_MAX)));
        }
        Ok(Self { lufs, true_peak })
    }

    /// La sonie intégrée visée, en dixièmes de LUFS.
    #[must_use]
    pub const fn lufs(self) -> Option<i32> {
        self.lufs
    }

    /// Le plafond de crête vraie, en dixièmes de dBTP.
    #[must_use]
    pub const fn true_peak(self) -> Option<i32> {
        self.true_peak
    }

    /// Ni cible ni plafond : l'export reste tel qu'avant.
    #[must_use]
    pub const fn is_off(&self) -> bool {
        self.lufs.is_none() && self.true_peak.is_none()
    }
}

/// Le refus de `value` pour `what`, entre `bounds`.
const fn refused(what: &'static str, value: i32, (min, max): (i32, i32)) -> MasterError {
    MasterError {
        what,
        value,
        min,
        max,
    }
}

/// Ce qui s'écrit du master : ses deux champs en dixièmes, chacun tu
/// quand il est vide.
#[derive(Serialize, Deserialize)]
#[serde(rename = "Master", deny_unknown_fields)]
#[cfg_attr(feature = "schema", derive(schemars::JsonSchema))]
struct Stored {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    lufs_tenths: Option<i32>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    true_peak_tenths: Option<i32>,
}

impl From<Master> for Stored {
    fn from(master: Master) -> Self {
        Self {
            lufs_tenths: master.lufs,
            true_peak_tenths: master.true_peak,
        }
    }
}

impl TryFrom<Stored> for Master {
    type Error = MasterError;

    fn try_from(stored: Stored) -> Result<Self, MasterError> {
        Self::new(stored.lufs_tenths, stored.true_peak_tenths)
    }
}

#[cfg(test)]
mod tests {
    use std::error::Error as StdError;

    use super::*;

    #[test]
    fn a_master_is_written_in_tenths_and_round_trips() -> Result<(), Box<dyn StdError>> {
        let master = Master::new(Some(-140), Some(-10))?;
        let json = serde_json::to_string(&master)?;
        assert_eq!(json, r#"{"lufs_tenths":-140,"true_peak_tenths":-10}"#);
        assert_eq!(serde_json::from_str::<Master>(&json)?, master);
        assert_eq!(serde_json::to_string(&Master::OFF)?, "{}");
        Ok(())
    }

    #[test]
    fn a_target_or_a_ceiling_out_of_bounds_is_refused_even_from_a_file() {
        assert_eq!(
            Master::new(Some(-20), None),
            Err(refused("lufs", -20, (LUFS_MIN, LUFS_MAX)))
        );
        assert_eq!(
            Master::new(None, Some(5)),
            Err(refused("true_peak", 5, (PEAK_MIN, PEAK_MAX)))
        );
        let read = serde_json::from_str::<Master>(r#"{"true_peak_tenths":5}"#);
        assert!(read.is_err_and(|error| error.to_string().contains("true_peak 5")));
    }
}
