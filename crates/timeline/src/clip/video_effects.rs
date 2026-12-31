//! Les effets de l'image d'un clip (SV-446) : flou, netteté, vignette,
//! grain, noir et blanc, et un look importé en LUT `.cube`, ce que
//! Premiere (Lumetri, Flou gaussien), Resolve et `CapCut` posent sur un
//! clip.
//!
//! **Chaque effet est une force de `0` à `100`, fixe ou animée** par des
//! images clés posées dans le temps du clip (SV-422), comme l'opacité :
//! elles suivent l'image quand on coupe, rogne ou accélère. Le rendu
//! traduit chaque force en filtre ffmpeg ; une force nulle tout le long
//! n'en ajoute aucun.
//!
//! **La LUT est nommée par son chemin** : le fichier reste où il est, le
//! projet ne le copie pas, comme un média. C'est le serveur qui l'ouvre et
//! le juge avant de l'écrire ; le domaine ne lit aucun fichier.
//!
//! **L'incrustation et le masque en sont** (SV-447, `key.rs`, `mask.rs`) :
//! ils rendent transparente une part de l'image, et le rendu les pose avec
//! les effets.
//!
//! **Le neutre ne s'écrit pas**, ni l'effet nul : un clip sans effet
//! s'écrit comme avant SV-446.

use serde::{Deserialize, Serialize};

use super::pose::level;
mod key;
mod mask;

pub use self::key::{Key, Rgb};
pub use self::mask::{Mask, Shape, Share};
use crate::animated::Animated;
use crate::error::Error;
use crate::timecode::Timecode;

/// Une force d'effet, en centièmes : `0` sans effet, `100` la plus forte.
pub type Amount = Animated<0, 100>;

/// Les effets de l'image d'un clip.
///
/// ```
/// use svarog_timeline::{Animated, Level, Lut, VideoEffects};
///
/// # fn main() -> Result<(), Box<dyn std::error::Error>> {
/// let mut look = VideoEffects::NEUTRAL;
/// assert!(look.is_neutral());
/// look.blur = Animated::Fixed(Level::new(30)?);
/// look.lut = Some(Lut::full("/looks/chaud.cube".to_owned()));
/// assert!(!look.is_neutral());
/// let read: VideoEffects = serde_json::from_str(r#"{"grain": 20}"#)?;
/// assert_eq!(read.grain, Animated::Fixed(Level::new(20)?));
/// assert_eq!(serde_json::to_string(&read)?, r#"{"grain":20}"#);
/// # Ok(())
/// # }
/// ```
#[derive(Debug, Clone, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(default, deny_unknown_fields)]
#[cfg_attr(feature = "schema", derive(schemars::JsonSchema))]
pub struct VideoEffects {
    /// Flou gaussien : `100` brouille l'image d'un rayon d'un
    /// cinquante-quatrième de sa hauteur.
    #[serde(skip_serializing_if = "is_off")]
    pub blur: Amount,
    /// Netteté (masque flou) : `100` relève les contours d'une fois et
    /// demie leur écart.
    #[serde(skip_serializing_if = "is_off")]
    pub sharpen: Amount,
    /// Vignette : les bords assombris, jusqu'au noir aux coins à `100`.
    #[serde(skip_serializing_if = "is_off")]
    pub vignette: Amount,
    /// Grain de pellicule, sur la luminance, renouvelé à chaque trame.
    #[serde(skip_serializing_if = "is_off")]
    pub grain: Amount,
    /// Noir et blanc : `100` ôte toute la couleur, `50` la moitié.
    #[serde(skip_serializing_if = "is_off")]
    pub monochrome: Amount,
    /// Un look importé, et sa force ; aucun par défaut.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub lut: Option<Lut>,
    /// Le fond rendu transparent (SV-447) ; aucun par défaut.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub key: Option<Key>,
    /// La forme hors de laquelle l'image est transparente (SV-447).
    #[serde(skip_serializing_if = "Option::is_none")]
    pub mask: Option<Mask>,
}

/// Une LUT 3D `.cube` posée sur l'image, et sa force.
#[derive(Debug, Clone, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
#[cfg_attr(feature = "schema", derive(schemars::JsonSchema))]
pub struct Lut {
    /// Le fichier `.cube`, tel que le serveur l'a trouvé et jugé.
    pub path: String,
    /// Sa force, en centièmes : `100` l'image passée par la LUT, `0`
    /// l'image telle quelle, entre les deux un mélange ; `100` absente.
    #[serde(default = "full", skip_serializing_if = "is_full")]
    pub strength: Amount,
}

/// Une force de `0` tout le long.
const OFF: Amount = Animated::Fixed(level(0));

/// La force entière d'une LUT.
const FULL: Amount = Animated::Fixed(level(100));

impl VideoEffects {
    /// L'image telle quelle : celle d'avant SV-446.
    pub const NEUTRAL: Self = Self {
        blur: OFF,
        sharpen: OFF,
        vignette: OFF,
        grain: OFF,
        monochrome: OFF,
        lut: None,
        key: None,
        mask: None,
    };

    /// Vrai pour l'image telle quelle tout le long du clip.
    ///
    /// Par référence : `serde` l'appelle ainsi pour taire le champ d'un
    /// clip sans effet.
    #[must_use]
    pub fn is_neutral(&self) -> bool {
        *self == Self::NEUTRAL
    }

    /// Les cinq forces, dans l'ordre de l'inspecteur : flou, netteté,
    /// vignette, grain, noir et blanc ; la force de la LUT n'en est pas.
    #[must_use]
    pub const fn amounts(&self) -> [&Amount; 5] {
        [
            &self.blur,
            &self.sharpen,
            &self.vignette,
            &self.grain,
            &self.monochrome,
        ]
    }

    /// Vrai si une part de l'image devient transparente : incrustation ou
    /// masque.
    #[must_use]
    pub const fn cuts_out(&self) -> bool {
        self.key.is_some() || self.mask.is_some()
    }

    /// Chaque force, celle de la LUT comprise, passée par `each` : le
    /// début rogné, la vitesse changée (`animated/cut.rs`).
    fn mapped(&self, each: impl Fn(&Amount) -> Result<Amount, Error>) -> Result<Self, Error> {
        let lut = match &self.lut {
            Some(lut) => Some(Lut {
                path: lut.path.clone(),
                strength: each(&lut.strength)?,
            }),
            None => None,
        };
        let mask = self
            .mask
            .as_ref()
            .map(|mask| mask.mapped(&each))
            .transpose()?;
        Ok(Self {
            blur: each(&self.blur)?,
            sharpen: each(&self.sharpen)?,
            vignette: each(&self.vignette)?,
            grain: each(&self.grain)?,
            monochrome: each(&self.monochrome)?,
            lut,
            key: self.key,
            mask,
        })
    }

    /// Chaque image clé passée par `clock`, comme celles de la
    /// transformation.
    pub(crate) fn retimed(
        &self,
        clock: &impl Fn(Timecode) -> Result<Timecode, Error>,
    ) -> Result<Self, Error> {
        self.mapped(|amount| amount.retimed(clock))
    }

    /// Les effets des deux moitiés d'un clip coupé à `cut`, instant du
    /// clip : chaque moitié a ses images clés, et une à la coupure.
    pub(crate) fn split(&self, cut: Timecode) -> Result<(Self, Self), Error> {
        let left = self.mapped(|amount| Ok(amount.split(cut)?.0))?;
        let right = self.mapped(|amount| Ok(amount.split(cut)?.1))?;
        Ok((left, right))
    }
}

impl Lut {
    /// La LUT `path`, à sa force entière.
    #[must_use]
    pub const fn full(path: String) -> Self {
        Self {
            path,
            strength: FULL,
        }
    }
}

impl Default for VideoEffects {
    fn default() -> Self {
        Self::NEUTRAL
    }
}

/// Vrai pour une force nulle tout le long ; par référence, comme `serde`
/// l'appelle.
fn is_off(amount: &Amount) -> bool {
    *amount == OFF
}

/// La force d'une LUT absente du fichier.
const fn full() -> Amount {
    FULL
}

/// Vrai pour la force entière tout le long.
fn is_full(amount: &Amount) -> bool {
    *amount == FULL
}

#[cfg(test)]
mod tests;
