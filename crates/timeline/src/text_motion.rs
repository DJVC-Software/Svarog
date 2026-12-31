//! L'entrée et la sortie animées d'un calque texte (SV-427) : un geste
//! prêt — fondu, glissement, zoom, pop, rebond, machine à écrire — et sa
//! durée.
//!
//! **L'immobile ne s'écrit pas.** Un calque sans animation — tout projet
//! d'avant ce ticket — se relit avec [`TextMotion::default`] et se réécrit sans
//! le champ, à l'octet : [`TextLayer`](crate::TextLayer) le tait par
//! `skip_serializing_if`.
//!
//! La durée est un [`Timecode`], de 1/10 à 2 s ; la règle vit dans
//! `TryFrom`, que la désérialisation emprunte : un fichier ne la contourne
//! pas. Une sortie se lit comme une entrée jouée à rebours : « glisser vers
//! le haut » entre par le bas et sort par le haut.

use std::num::NonZeroU32;

use serde::{Deserialize, Serialize};

use crate::error::{Error, TextError};
use crate::frame_rate::FrameRate;
use crate::timecode::Timecode;

/// L'entrée et la sortie d'un calque ; `None` de chaque côté sans geste.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(default, deny_unknown_fields)]
#[cfg_attr(feature = "schema", derive(schemars::JsonSchema))]
pub struct TextMotion {
    /// Le geste qui ouvre le calque, au début de son intervalle.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub entrance: Option<Animation>,
    /// Le geste qui le ferme, à la fin de son intervalle.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub exit: Option<Animation>,
}

impl TextMotion {
    /// Vrai sans entrée ni sortie : ce qui ne s'écrit pas au fichier.
    #[must_use]
    pub const fn is_still(&self) -> bool {
        self.entrance.is_none() && self.exit.is_none()
    }
}

/// Un geste et sa durée.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
#[cfg_attr(feature = "schema", derive(schemars::JsonSchema))]
pub struct Animation {
    /// Le geste.
    pub kind: AnimationKind,
    // Privé : la seule écriture passe par `Lasting::try_from`, y compris
    // depuis un fichier.
    duration: Lasting,
}

impl Animation {
    /// Durée d'un geste sans durée nommée : une demi-seconde, sauf le pop,
    /// bref par nature (0,12 s).
    #[must_use]
    pub const fn usual(kind: AnimationKind) -> Timecode {
        match kind {
            AnimationKind::Pop => POP,
            _ => HALF,
        }
    }

    /// [`Animation::usual`] ramenée à un nombre entier d'images à `rate`
    /// (SV-478) : un pop de 0,12 s fait trois images à 24 i/s (0,125 s),
    /// quatre à 30 i/s, et ne tombe jamais entre deux images. Au moins
    /// 1/10 s, la plus courte des durées.
    #[must_use]
    pub fn usual_at(kind: AnimationKind, rate: FrameRate) -> Timecode {
        let usual = Self::usual(kind);
        let (fps_num, fps_den) = (i128::from(rate.num().get()), i128::from(rate.den().get()));
        let (num, den) = (i128::from(usual.num()), i128::from(usual.den().get()));
        let exact = num * fps_num * 2 / (den * fps_den);
        let mut frames = i64::try_from(exact.div_euclid(2) + exact.rem_euclid(2)).unwrap_or(1);
        loop {
            match Timecode::from_frames(frames.max(1), rate) {
                Ok(duration) if duration >= SHORTEST => return duration,
                Ok(_) => frames = frames.max(1) + 1,
                Err(_) => return usual,
            }
        }
    }

    /// Le geste `kind` en `duration`.
    ///
    /// # Errors
    ///
    /// [`TextError::MotionDuration`] hors de 1/10 à 2 s.
    pub fn new(kind: AnimationKind, duration: Timecode) -> Result<Self, Error> {
        Ok(Self {
            kind,
            duration: Lasting::try_from(duration)?,
        })
    }

    /// Ce que dure le geste.
    #[must_use]
    pub const fn duration(&self) -> Timecode {
        self.duration.0
    }
}

/// Les gestes prêts.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
#[cfg_attr(feature = "schema", derive(schemars::JsonSchema))]
pub enum AnimationKind {
    /// L'opacité de 0 à 1.
    Fade,
    /// Monte en place depuis le bas, en fondu.
    SlideUp,
    /// Descend en place depuis le haut, en fondu.
    SlideDown,
    /// Va vers la gauche, depuis la droite, en fondu.
    SlideLeft,
    /// Va vers la droite, depuis la gauche, en fondu.
    SlideRight,
    /// Grandit de la moitié de son corps au corps entier, en fondu.
    Zoom,
    /// Paraît plus grand d'un quart, puis revient à son corps.
    Pop,
    /// Tombe d'en haut et rebondit en place.
    Bounce,
    /// Les caractères paraissent un à un.
    Typewriter,
}

/// Une demi-seconde.
const HALF: Timecode = at(1, 2);
/// 0,12 s, le pop des épisodes.
const POP: Timecode = at(3, 25);
/// La plus courte des durées.
const SHORTEST: Timecode = at(1, 10);
/// La plus longue.
const LONGEST: Timecode = at(2, 1);

/// `num / den` secondes, pour une fraction déjà réduite dont `den ≥ 1`.
const fn at(num: i64, den: u32) -> Timecode {
    Timecode {
        num,
        den: NonZeroU32::MIN.saturating_add(den.saturating_sub(1)),
    }
}

/// Une durée de 1/10 à 2 s.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(try_from = "Timecode", into = "Timecode")]
#[cfg_attr(feature = "schema", derive(schemars::JsonSchema), schemars(inline))]
struct Lasting(Timecode);

impl TryFrom<Timecode> for Lasting {
    type Error = Error;

    fn try_from(duration: Timecode) -> Result<Self, Error> {
        if duration < SHORTEST || duration > LONGEST {
            return Err(TextError::MotionDuration {
                num: duration.num(),
                den: duration.den().get(),
            }
            .into());
        }
        Ok(Self(duration))
    }
}

impl From<Lasting> for Timecode {
    fn from(lasting: Lasting) -> Self {
        lasting.0
    }
}

#[cfg(test)]
mod tests;
