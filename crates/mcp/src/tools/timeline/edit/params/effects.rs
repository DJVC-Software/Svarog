//! Le champ `effects` de `set_clip` (SV-414) : les effets du son d'un
//! clip, et depuis SV-446 ceux de son image (`picture.rs`), en un objet
//! de la forme de `color` (`color.rs`) : un champ, un pas, chaque membre
//! absent gardé, un objet vide refusé en `empty_update`, une borne
//! dépassée en `invalid_params`, le son et l'image nommés ensemble en
//! `exclusive_params`.

use rmcp::schemars;
use serde::Deserialize;
use svarog_timeline::{Band, ClipEffects, Strength};

use super::keyed::{Member, MemberParam};
use super::picture::{LutGiven, LutParams, PictureMembers, present};
use super::setting::ClipSetting;
use super::transform::member;
use crate::error::adapter::{EMPTY_UPDATE, EXCLUSIVE_PARAMS};
use crate::error::{ToolError, tool_error};

/// Les effets du son ou de l'image d'un clip, jamais les deux dans un
/// appel ; chaque membre absent garde sa valeur. Ceux de l'image sont un
/// entier, fixe pendant tout le clip, ou `{"keys": [{"at", "value",
/// "ease"}]}`, animé comme `transform`.
#[derive(Debug, Deserialize, schemars::JsonSchema)]
#[serde(deny_unknown_fields)]
pub(in crate::tools::timeline::edit) struct EffectsParams {
    /// Graves (100 Hz), en décibels, de `-12` à `12` ; `0` tels quels.
    #[schemars(range(min = -12, max = 12))]
    low: Option<i32>,
    /// Médiums (1 kHz), en décibels, de `-12` à `12`.
    #[schemars(range(min = -12, max = 12))]
    mid: Option<i32>,
    /// Aigus (8 kHz), en décibels, de `-12` à `12`.
    #[schemars(range(min = -12, max = 12))]
    high: Option<i32>,
    /// Force du compresseur, de `0` (aucun) à `100` : un son fort baisse,
    /// un faible monte.
    #[schemars(range(min = 0, max = 100))]
    compress: Option<i32>,
    /// Force de la réduction de bruit (souffle), de `0` à `100`.
    #[schemars(range(min = 0, max = 100))]
    denoise: Option<i32>,
    /// Voix claire : graves sourdes coupées sous 80 Hz, présence relevée
    /// à 3 kHz.
    clear_voice: Option<bool>,
    /// Flou de l'image, de `0` à `100` : à `100`, un rayon d'un
    /// cinquante-quatrième de la hauteur du cadre.
    #[schemars(with = "Option<Member<0, 100>>")]
    blur: Option<MemberParam>,
    /// Netteté, de `0` à `100` : les contours relevés.
    #[schemars(with = "Option<Member<0, 100>>")]
    sharpen: Option<MemberParam>,
    /// Vignette, de `0` à `100` : les bords assombris, noirs aux coins à
    /// `100`.
    #[schemars(with = "Option<Member<0, 100>>")]
    vignette: Option<MemberParam>,
    /// Grain de pellicule sur la luminance, de `0` à `100`.
    #[schemars(with = "Option<Member<0, 100>>")]
    grain: Option<MemberParam>,
    /// Noir et blanc, de `0` (la couleur) à `100` (plus aucune).
    #[schemars(with = "Option<Member<0, 100>>")]
    monochrome: Option<MemberParam>,
    /// Un look importé, LUT 3D `.cube`, et sa force ; `null` le retire.
    #[serde(default, deserialize_with = "present")]
    #[schemars(with = "Option<LutParams>")]
    lut: LutGiven,
}

/// Ce qu'un appel change des effets : chaque membre nommé, déjà borné.
#[derive(Clone, Copy)]
pub(in crate::tools::timeline::edit) struct EffectsPatch {
    bands: [Option<Band>; 3],
    compress: Option<Strength>,
    denoise: Option<Strength>,
    clear_voice: Option<bool>,
}

impl EffectsParams {
    /// Le réglage que l'appel décrit, du son ou de l'image, chaque membre
    /// borné.
    ///
    /// # Errors
    ///
    /// `empty_update` si aucun membre n'est nommé ; `exclusive_params` si
    /// le son et l'image le sont ensemble ; `invalid_params` si l'un sort
    /// de ses bornes ; `invalid_time` pour un instant mal écrit.
    pub(in crate::tools::timeline::edit) fn setting(self) -> Result<ClipSetting, ToolError> {
        let picture = PictureMembers {
            amounts: [
                self.blur,
                self.sharpen,
                self.vignette,
                self.grain,
                self.monochrome,
            ],
            lut: self.lut,
        };
        let patch = EffectsPatch {
            bands: [
                member("effects", self.low, "low")?,
                member("effects", self.mid, "mid")?,
                member("effects", self.high, "high")?,
            ],
            compress: member("effects", self.compress, "compress")?,
            denoise: member("effects", self.denoise, "denoise")?,
            clear_voice: self.clear_voice,
        };
        let named = patch.bands.iter().any(Option::is_some)
            || patch.compress.is_some()
            || patch.denoise.is_some()
            || patch.clear_voice.is_some();
        match (named, picture.named()) {
            (false, false) => Err(tool_error(EMPTY_UPDATE, "effects sans membre à changer")),
            (true, false) => Ok(ClipSetting::Effects(patch)),
            (false, true) => Ok(ClipSetting::Picture(picture.patch()?)),
            (true, true) => Err(tool_error(
                EXCLUSIVE_PARAMS,
                "effects : le son et l'image sont deux réglages, un appel chacun",
            )),
        }
    }
}

impl EffectsPatch {
    /// `base` dont chaque membre nommé par l'appel est remplacé.
    pub(in crate::tools::timeline::edit) fn over(self, base: ClipEffects) -> ClipEffects {
        let [low, mid, high] = self.bands;
        ClipEffects {
            low: low.unwrap_or(base.low),
            mid: mid.unwrap_or(base.mid),
            high: high.unwrap_or(base.high),
            compress: self.compress.unwrap_or(base.compress),
            denoise: self.denoise.unwrap_or(base.denoise),
            clear_voice: self.clear_voice.unwrap_or(base.clear_voice),
        }
    }
}
