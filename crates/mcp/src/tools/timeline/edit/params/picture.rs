//! Les membres de l'image de `set_clip { effects }` (SV-446) : flou,
//! netteté, vignette, grain, noir et blanc, chacun une force fixe ou
//! animée (`keyed.rs`), et la LUT.
//!
//! **Un objet `effects`, deux réglages du domaine.** Les effets du son
//! (SV-414) et ceux de l'image s'écrivent chacun en un pas ; un appel qui
//! nomme les deux en ferait deux, et la règle « un seul réglage par
//! appel » (`setting.rs`) le refuse en `exclusive_params`.
//!
//! **La LUT se juge avant la commande** (`edit/lut.rs`) : son chemin
//! passe la porte des racines, puis le fichier est lu et jugé
//! (`check_cube`). Ici, elle n'est encore qu'un chemin écrit.

use rmcp::schemars;
use serde::{Deserialize, Deserializer};
use svarog_timeline::{Amount, Lut, VideoEffects};

use crate::error::ToolError;
use crate::tools::paths::ToolPath;

use super::keyed::{Member, MemberParam, animated};

/// La LUT que l'appel pose.
#[derive(Debug, Deserialize, schemars::JsonSchema)]
#[serde(deny_unknown_fields)]
pub(in crate::tools::timeline::edit) struct LutParams {
    /// Le fichier `.cube` (LUT 3D), en chemin absolu sous une racine
    /// autorisée ; il est lu et jugé avant d'être écrit.
    path: ToolPath,
    /// Force de la LUT, de `0` (l'image telle quelle) à `100` (défaut,
    /// l'image passée par la LUT), fixe ou animée.
    #[serde(default)]
    #[schemars(with = "Option<Member<0, 100>>")]
    strength: Option<MemberParam>,
}

/// Ce que l'appel écrit de la LUT : rien, `null`, ou une LUT.
#[derive(Debug, Default)]
pub(in crate::tools::timeline::edit) enum LutGiven {
    /// Absente de l'appel : la LUT du clip gardée.
    #[default]
    Absent,
    /// `null` : la LUT retirée.
    Removed,
    /// Une LUT à poser.
    Given(LutParams),
}

/// Les membres de l'image, tels que l'appel les écrit.
pub(in crate::tools::timeline::edit) struct PictureMembers {
    pub(super) amounts: [Option<MemberParam>; 5],
    pub(super) lut: LutGiven,
}

/// La LUT que l'appel change.
#[derive(Debug, Clone)]
enum LutChange {
    /// `null` : la LUT retirée.
    Removed,
    /// Un chemin pas encore jugé.
    Written(ToolPath, Amount),
    /// Un fichier jugé, sous une racine.
    Checked(Lut),
}

/// Ce qu'un appel change des effets de l'image : chaque membre nommé,
/// déjà borné.
#[derive(Debug, Clone)]
pub(in crate::tools::timeline::edit) struct PicturePatch {
    amounts: [Option<Amount>; 5],
    lut: Option<LutChange>,
}

/// Les noms des cinq forces, dans l'ordre de [`VideoEffects::amounts`].
const NAMES: [&str; 5] = ["blur", "sharpen", "vignette", "grain", "monochrome"];

impl PictureMembers {
    /// Vrai si l'appel nomme un membre de l'image.
    pub(super) fn named(&self) -> bool {
        self.amounts.iter().any(Option::is_some) || !matches!(self.lut, LutGiven::Absent)
    }

    /// Le changement que l'appel décrit, chaque force bornée.
    ///
    /// # Errors
    ///
    /// `invalid_params` pour une force hors bornes ou des images clés qui
    /// ne se suivent pas ; `invalid_time` pour un instant mal écrit.
    pub(super) fn patch(self) -> Result<PicturePatch, ToolError> {
        let mut amounts: [Option<Amount>; 5] = Default::default();
        for ((slot, given), name) in amounts.iter_mut().zip(self.amounts).zip(NAMES) {
            *slot = animated(given, "effects", name)?;
        }
        let lut = match self.lut {
            LutGiven::Absent => None,
            LutGiven::Removed => Some(LutChange::Removed),
            LutGiven::Given(lut) => {
                let strength = animated(lut.strength, "effects", "lut.strength")?;
                let strength = strength.unwrap_or(Amount::Fixed(full()));
                Some(LutChange::Written(lut.path, strength))
            }
        };
        Ok(PicturePatch { amounts, lut })
    }
}

impl PicturePatch {
    /// Le chemin de LUT que l'appel écrit, s'il en pose une à juger.
    pub(in crate::tools::timeline::edit) fn written_lut(&self) -> Option<&ToolPath> {
        match &self.lut {
            Some(LutChange::Written(path, _)) => Some(path),
            _ => None,
        }
    }

    /// Le même changement, la LUT écrite remplacée par `path`, jugé.
    pub(in crate::tools::timeline::edit) fn checked(self, path: String) -> Self {
        let lut = match self.lut {
            Some(LutChange::Written(_, strength)) => {
                Some(LutChange::Checked(Lut { path, strength }))
            }
            other => other,
        };
        Self { lut, ..self }
    }

    /// `base` dont chaque membre nommé par l'appel est remplacé ; une LUT
    /// qui n'a pas été jugée ne s'écrit pas.
    pub(in crate::tools::timeline::edit) fn over(self, base: VideoEffects) -> VideoEffects {
        let [blur, sharpen, vignette, grain, monochrome] = self.amounts;
        let lut = match self.lut {
            None | Some(LutChange::Written(..)) => base.lut,
            Some(LutChange::Removed) => None,
            Some(LutChange::Checked(lut)) => Some(lut),
        };
        VideoEffects {
            blur: blur.unwrap_or(base.blur),
            sharpen: sharpen.unwrap_or(base.sharpen),
            vignette: vignette.unwrap_or(base.vignette),
            grain: grain.unwrap_or(base.grain),
            monochrome: monochrome.unwrap_or(base.monochrome),
            lut,
            ..base
        }
    }
}

/// Lit `lut`, présent : `null` la retire ; son absence, que `serde`
/// remplit par défaut, n'atteint pas cette lecture.
///
/// # Errors
///
/// Ce que la lecture de [`LutParams`] refuse.
pub(super) fn present<'de, D: Deserializer<'de>>(given: D) -> Result<LutGiven, D::Error> {
    let lut = Option::<LutParams>::deserialize(given)?;
    Ok(lut.map_or(LutGiven::Removed, LutGiven::Given))
}

/// La force entière d'une LUT.
const fn full() -> svarog_timeline::Level<0, 100> {
    match svarog_timeline::Level::new(100) {
        Ok(level) => level,
        Err(_) => unreachable!(),
    }
}
