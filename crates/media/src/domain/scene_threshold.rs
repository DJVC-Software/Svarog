//! Le seuil au-delà duquel une trame ouvre une nouvelle scène.
//!
//! Le score d'une trame est la part de sa luminance qui diffère de la
//! trame précédente, ramenée à [0, 1] : c'est l'échelle de l'expression
//! `scene` du filtre `select` de ffmpeg et de sa documentation
//! (`select='gt(scene,0.4)'`). `0` retient chaque trame, `1` n'en retient
//! aucune — aucune image n'est à l'opposé exact de la précédente. Le
//! détecteur (`scenes.rs`) traduit vers l'échelle de son filtre.

/// Seuil de coupe de scène, dans [0, 1].
#[derive(Debug, Clone, Copy, PartialEq, PartialOrd)]
pub struct SceneThreshold(f64);

/// Une valeur hors de [0, 1], ou qui n'est pas un nombre.
#[derive(Debug, thiserror::Error)]
#[error("seuil de scène {value} : attendu dans [0, 1]")]
pub struct InvalidSceneThreshold {
    /// Valeur refusée, telle que reçue.
    pub value: f64,
}

impl SceneThreshold {
    /// 0,4 : la valeur d'usage, celle de la documentation de ffmpeg. Elle
    /// retient un changement de plan franc et laisse passer les mouvements
    /// de caméra, les fondus lents et le bruit d'encodage.
    pub const DEFAULT: Self = Self(0.4);

    /// Seuil `value`, dans [0, 1].
    ///
    /// # Errors
    ///
    /// [`InvalidSceneThreshold`] hors de [0, 1], ou pour `NaN` et l'infini.
    pub fn new(value: f64) -> Result<Self, InvalidSceneThreshold> {
        if value.is_finite() && (0.0..=1.0).contains(&value) {
            Ok(Self(value))
        } else {
            Err(InvalidSceneThreshold { value })
        }
    }

    /// La valeur, dans [0, 1].
    #[must_use]
    pub const fn value(self) -> f64 {
        self.0
    }
}

impl Default for SceneThreshold {
    fn default() -> Self {
        Self::DEFAULT
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Le motif binaire : une valeur acceptée est rendue telle quelle, à
    /// l'égalité près qu'un flottant ne sait pas dire.
    fn bits(value: f64) -> Result<u64, InvalidSceneThreshold> {
        Ok(SceneThreshold::new(value)?.value().to_bits())
    }

    #[test]
    fn the_bounds_and_the_usual_value_are_accepted() -> Result<(), InvalidSceneThreshold> {
        assert_eq!(bits(0.0)?, 0.0f64.to_bits());
        assert_eq!(bits(0.4)?, 0.4f64.to_bits());
        assert_eq!(bits(1.0)?, 1.0f64.to_bits());
        Ok(())
    }

    #[test]
    fn the_default_is_the_documented_four_tenths() {
        assert_eq!(
            SceneThreshold::default().value().to_bits(),
            0.4f64.to_bits()
        );
    }

    #[test]
    fn anything_outside_zero_to_one_or_not_a_number_is_refused() {
        for value in [-0.1, 1.1, f64::NAN, f64::INFINITY, f64::NEG_INFINITY] {
            let refusal = SceneThreshold::new(value)
                .map_or_else(|error| error.to_string(), |ok| format!("accepté : {ok:?}"));
            assert_eq!(
                refusal,
                format!("seuil de scène {value} : attendu dans [0, 1]")
            );
        }
    }
}
