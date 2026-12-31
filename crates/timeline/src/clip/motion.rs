//! Les mouvements de caméra d'un clip (SV-431) : des coups de zoom, des
//! tremblements, une pulsation sur des instants — souvent les temps forts
//! d'une musique (SV-432).
//!
//! **Des effets, pas des images clés.** Un coup de zoom qui retombe en
//! exponentielle coûterait une dizaine d'images clés, une pulsation sur
//! quarante mesures quatre cents : le clip garde l'événement, le rendu
//! (`render/compile/camera.rs`) en écrit la courbe.
//!
//! **Les instants sont ceux de la piste**, pas du clip : un punch posé sur
//! un temps fort y reste quand le clip se rogne, se coupe ou change de
//! vitesse, comme un marqueur. Couper un clip laisse donc le mouvement
//! entier à chaque moitié : chacune ne joue que ce qui tombe sur elle, et
//! un punch posé juste avant la coupe finit de retomber sur la droite.
//!
//! **Le neutre ne s'écrit pas** : un clip sans mouvement s'écrit comme
//! avant SV-431.

use serde::{Deserialize, Serialize};

use crate::level::Level;
use crate::timecode::Timecode;

/// Les mouvements de caméra d'un clip.
///
/// ```
/// use svarog_timeline::{Level, Motion, Punch, Timecode};
///
/// # fn main() -> Result<(), Box<dyn std::error::Error>> {
/// let mut motion = Motion::STILL;
/// assert!(motion.is_still());
/// motion.punch.push(Punch { at: Timecode::new(3, 2)?, strength: Level::new(14)? });
/// assert!(!motion.is_still());
/// let read: Motion = serde_json::from_str(r#"{"punch": [{"at": "3/2", "strength": 14}]}"#)?;
/// assert_eq!(read, motion);
/// # Ok(())
/// # }
/// ```
#[derive(Debug, Clone, PartialEq, Eq, Hash, Default, Serialize, Deserialize)]
#[serde(default, deny_unknown_fields)]
#[cfg_attr(feature = "schema", derive(schemars::JsonSchema))]
pub struct Motion {
    /// Les coups de zoom.
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub punch: Vec<Punch>,
    /// Les tremblements.
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub shake: Vec<Shake>,
    /// La pulsation, s'il y en a une.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub pulse: Option<Pulse>,
}

/// Un coup de zoom : l'image grandit d'un coup à `at`, puis retombe en
/// exponentielle (constante de 0,13 s) et rejoint sa taille en 0,6 s.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
#[cfg_attr(feature = "schema", derive(schemars::JsonSchema))]
pub struct Punch {
    /// L'instant de la piste où il frappe.
    pub at: Timecode,
    /// L'agrandissement au pic, en centièmes : `14` grandit de 14 %.
    pub strength: Level<1, 100>,
}

/// Un tremblement : l'image se décale et tourne au hasard — un hasard
/// fixé par la trame, le même à chaque rendu —, de moins en moins, de
/// `at` à `at + duration`.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
#[cfg_attr(feature = "schema", derive(schemars::JsonSchema))]
pub struct Shake {
    /// L'instant de la piste où il commence, au plus fort.
    pub at: Timecode,
    /// Le temps qu'il met à s'éteindre ; positif.
    pub duration: Timecode,
    /// Sa force, en centièmes : à `100`, un décalage jusqu'à un
    /// dix-huitième du petit côté du cadre (60 px sur 1080) et une
    /// rotation jusqu'à 3°.
    pub strength: Level<1, 100>,
}

/// Une pulsation : un petit coup de zoom sur chaque instant, qui retombe
/// en 0,4 s (constante de 0,1 s).
#[derive(Debug, Clone, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
#[cfg_attr(feature = "schema", derive(schemars::JsonSchema))]
pub struct Pulse {
    /// L'agrandissement à chaque instant, en centièmes.
    pub strength: Level<1, 100>,
    /// Les instants de la piste où elle bat.
    pub at: Vec<Timecode>,
}

impl Motion {
    /// Aucun mouvement : l'image du clip telle que la caméra la cadre.
    pub const STILL: Self = Self {
        punch: Vec::new(),
        shake: Vec::new(),
        pulse: None,
    };

    /// Vrai sans aucun mouvement.
    ///
    /// Par référence : `serde` l'appelle ainsi pour taire le champ d'un
    /// clip immobile.
    #[must_use]
    pub fn is_still(&self) -> bool {
        self.punch.is_empty() && self.shake.is_empty() && self.pulse.is_none()
    }
}

#[cfg(test)]
mod tests {
    use crate::clip::Clip;
    use crate::ids::IdGen;
    use crate::media_ref::MediaRef;
    use crate::range::TimeRange;

    use super::*;

    type TestResult = Result<(), Box<dyn std::error::Error>>;

    /// Un clip de quatre secondes posé à 2 s, un punch à 3 s et un
    /// tremblement de 3,5 à 4,5 s.
    fn moving() -> Result<Clip, Box<dyn std::error::Error>> {
        let mut ids = IdGen::new();
        let media = MediaRef {
            id: ids.fresh()?,
            duration: Timecode::new(4, 1)?,
            has_video: true,
            audio_channels: 0,
            frame_rate: None,
        };
        let source = TimeRange::new(Timecode::ZERO, Timecode::new(4, 1)?)?;
        let mut clip = Clip::new(ids.fresh()?, &media, source, Timecode::new(2, 1)?)?;
        clip.motion.punch.push(Punch {
            at: Timecode::new(3, 1)?,
            strength: Level::new(14)?,
        });
        clip.motion.shake.push(Shake {
            at: Timecode::new(7, 2)?,
            duration: Timecode::new(1, 1)?,
            strength: Level::new(40)?,
        });
        Ok(clip)
    }

    #[test]
    fn a_still_clip_writes_no_motion_and_a_moving_one_round_trips() -> TestResult {
        let mut clip = moving()?;
        let json = serde_json::to_string(&clip)?;
        assert!(
            json.contains(r#""motion":{"punch":[{"at":"3/1","strength":14}],"shake":"#),
            "{json}"
        );
        assert_eq!(serde_json::from_str::<Clip>(&json)?, clip);
        clip.motion = Motion::STILL;
        assert!(!serde_json::to_string(&clip)?.contains("motion"));
        Ok(())
    }

    #[test]
    fn a_motion_beyond_its_bounds_or_with_an_unknown_member_is_refused() {
        for text in [
            r#"{"punch": [{"at": "1/1", "strength": 0}]}"#,
            r#"{"pulse": {"strength": 101, "at": []}}"#,
            r#"{"zoom": []}"#,
        ] {
            assert!(serde_json::from_str::<Motion>(text).is_err(), "{text}");
        }
    }

    #[test]
    fn a_split_clip_keeps_its_whole_motion_on_both_halves() -> TestResult {
        let clip = moving()?;
        let (left, right) = clip
            .split_at(Timecode::new(4, 1)?)?
            .ok_or("la coupe tombe dans le clip")?;
        // Les instants sont ceux de la piste : le tremblement commencé à
        // gauche finit de s'éteindre à droite.
        assert_eq!(left.motion, clip.motion);
        assert_eq!(right.motion, clip.motion);
        Ok(())
    }
}
