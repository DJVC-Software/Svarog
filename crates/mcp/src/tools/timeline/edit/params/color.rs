//! Le champ `color` de `set_clip` (SV-397) : la couleur de l'image d'un
//! clip corrigée, en un objet, de la forme de `transform`
//! (`transform.rs` dit pourquoi un objet) : un champ, un pas, chaque
//! membre absent gardé, un objet vide refusé en `empty_update`, une borne
//! dépassée en `invalid_params`.

use rmcp::schemars;
use serde::Deserialize;
use svarog_timeline::{ColorGrade, Level};

use super::transform::member;
use crate::error::adapter::EMPTY_UPDATE;
use crate::error::{ToolError, tool_error};

/// La correction de couleur de l'image d'un clip ; chaque membre absent
/// garde sa valeur.
#[derive(Debug, Deserialize, schemars::JsonSchema)]
#[serde(deny_unknown_fields)]
pub(in crate::tools::timeline::edit) struct ColorParams {
    /// Luminosité ajoutée, en centièmes : `0` telle quelle, `100` tout
    /// blanc, `-100` tout noir.
    #[schemars(range(min = -100, max = 100))]
    brightness: Option<i32>,
    /// Contraste, en centièmes : `100` tel quel, `0` un gris uni.
    #[schemars(range(min = 0, max = 200))]
    contrast: Option<i32>,
    /// Saturation, en centièmes : `100` telle quelle, `0` en gris.
    #[schemars(range(min = 0, max = 300))]
    saturation: Option<i32>,
    /// Gamma, en centièmes : `100` tel quel, au-dessus les tons moyens
    /// s'éclaircissent.
    #[schemars(range(min = 10, max = 1000))]
    gamma: Option<i32>,
    /// Température de la lumière, en kelvins : `6500` telle quelle, moins
    /// réchauffe, plus refroidit.
    #[schemars(range(min = 1000, max = 40000))]
    temperature: Option<i32>,
}

/// Ce qu'un appel change d'une correction : chaque membre nommé, déjà
/// borné ; les autres restent ceux du clip.
#[derive(Clone, Copy)]
pub(in crate::tools::timeline::edit) struct ColorPatch {
    brightness: Option<Level<-100, 100>>,
    contrast: Option<Level<0, 200>>,
    saturation: Option<Level<0, 300>>,
    gamma: Option<Level<10, 1000>>,
    temperature: Option<Level<1000, 40_000>>,
}

impl ColorParams {
    /// Le changement que l'appel décrit, chaque membre borné.
    ///
    /// # Errors
    ///
    /// `empty_update` si aucun membre n'est nommé ; `invalid_params` si
    /// l'un sort de ses bornes.
    pub(in crate::tools::timeline::edit) fn patch(self) -> Result<ColorPatch, ToolError> {
        let patch = ColorPatch {
            brightness: member("color", self.brightness, "brightness")?,
            contrast: member("color", self.contrast, "contrast")?,
            saturation: member("color", self.saturation, "saturation")?,
            gamma: member("color", self.gamma, "gamma")?,
            temperature: member("color", self.temperature, "temperature")?,
        };
        let named = patch.brightness.is_some()
            || patch.contrast.is_some()
            || patch.saturation.is_some()
            || patch.gamma.is_some()
            || patch.temperature.is_some();
        if !named {
            return Err(tool_error(EMPTY_UPDATE, "color sans membre à changer"));
        }
        Ok(patch)
    }
}

impl ColorPatch {
    /// `base` dont chaque membre nommé par l'appel est remplacé.
    pub(in crate::tools::timeline::edit) fn over(self, base: ColorGrade) -> ColorGrade {
        ColorGrade {
            brightness: self.brightness.unwrap_or(base.brightness),
            contrast: self.contrast.unwrap_or(base.contrast),
            saturation: self.saturation.unwrap_or(base.saturation),
            gamma: self.gamma.unwrap_or(base.gamma),
            temperature: self.temperature.unwrap_or(base.temperature),
        }
    }
}
