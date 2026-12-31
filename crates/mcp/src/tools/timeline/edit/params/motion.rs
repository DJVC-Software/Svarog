//! Le champ `motion` de `set_clip` (SV-431) : les mouvements de caméra
//! d'un clip, en un objet de la forme de `transform` (`transform.rs` dit
//! pourquoi un objet) : un champ, un pas, chaque membre absent gardé, un
//! objet vide refusé en `empty_update`.
//!
//! **Chaque membre nommé se remplace entier** : `punch` est la liste de
//! tous les punchs du clip, pas un ajout. L'agent qui en ajoute un relit
//! la liste (`timeline_inspect`) et la renvoie ; `[]` les retire tous, et
//! `pulse: {"at": []}` retire la pulsation.
//!
//! **`pulse.at: "bars"` suit une musique** (SV-432) : les temps forts du
//! clip `music_clip_id`, lus par `media_analyze { op: "beats" }` et portés
//! sur la piste, deviennent les instants de la pulsation au moment de
//! l'appel (`bars.rs`). Ils ne la suivent plus ensuite : déplacer la
//! musique demande de reposer la pulsation.

use rmcp::schemars;
use serde::Deserialize;
use serde_json::json;
use svarog_timeline::{ClipId, Level, Motion, Pulse, Punch, Shake, Timecode};

use crate::error::adapter::{EMPTY_UPDATE, INVALID_PARAMS};
use crate::error::{ToolError, tool_error};
use crate::tools::{ids, time};

/// La force d'un punch quand l'appel ne la dit pas, celle des épisodes.
const PUNCH: i32 = 14;
/// Celle d'un tremblement.
const SHAKE: i32 = 40;
/// Celle d'une pulsation.
const PULSE: i32 = 4;

/// Les mouvements de caméra d'un clip ; chaque membre absent garde sa
/// valeur, chaque membre nommé se remplace entier.
#[derive(Debug, Deserialize, schemars::JsonSchema)]
#[serde(deny_unknown_fields)]
pub(in crate::tools::timeline::edit) struct MotionParams {
    /// Les coups de zoom : l'image grandit d'un coup puis retombe en
    /// 0,6 s. `[]` les retire.
    punch: Option<Vec<PunchParams>>,
    /// Les tremblements : décalage et rotation au hasard qui s'éteignent.
    /// `[]` les retire.
    shake: Option<Vec<ShakeParams>>,
    /// La pulsation : un petit zoom sur chaque instant. `{"at": []}` la
    /// retire.
    pulse: Option<PulseParams>,
}

/// Un coup de zoom.
#[derive(Debug, Deserialize, schemars::JsonSchema)]
#[serde(deny_unknown_fields)]
struct PunchParams {
    /// L'instant de la piste où il frappe : `"num/den"`, `"HH:MM:SS.mmm"`
    /// ou secondes (`"2.5"`).
    at: String,
    /// L'agrandissement au pic, en centièmes ; 14 par défaut.
    #[schemars(range(min = 1, max = 100))]
    strength: Option<i32>,
}

/// Un tremblement.
#[derive(Debug, Deserialize, schemars::JsonSchema)]
#[serde(deny_unknown_fields)]
struct ShakeParams {
    /// L'instant de la piste où il commence, au plus fort, dans les
    /// formes de `punch.at`.
    at: String,
    /// Le temps qu'il met à s'éteindre, positif : `"0.5"`, `"1/2"`.
    duration: String,
    /// Sa force en centièmes : à 100, jusqu'à 60 px sur un cadre de 1080
    /// et 3° ; 40 par défaut.
    #[schemars(range(min = 1, max = 100))]
    strength: Option<i32>,
}

/// Une pulsation.
#[derive(Debug, Deserialize, schemars::JsonSchema)]
#[serde(deny_unknown_fields)]
struct PulseParams {
    /// L'agrandissement à chaque instant, en centièmes ; 4 par défaut.
    #[schemars(range(min = 1, max = 100))]
    strength: Option<i32>,
    /// Les instants de la piste, dans les formes de `punch.at`, ou
    /// `"bars"` : les temps forts du clip de musique `music_clip_id`.
    at: PulseAt,
    /// Le clip de musique dont `"bars"` prend les temps forts.
    music_clip_id: Option<String>,
}

/// Où la pulsation bat.
#[derive(Debug, Deserialize, schemars::JsonSchema)]
#[serde(untagged)]
enum PulseAt {
    /// Des instants de la piste.
    Instants(Vec<String>),
    /// `"bars"` : les temps forts d'une musique.
    Word(Bars),
}

/// Le seul mot que `pulse.at` accepte.
#[derive(Debug, Deserialize, schemars::JsonSchema)]
#[serde(rename_all = "snake_case")]
enum Bars {
    /// Les temps forts du clip de musique nommé.
    Bars,
}

/// Ce qu'un appel change des mouvements d'un clip.
#[derive(Debug, Clone)]
pub(in crate::tools::timeline::edit) struct MotionPatch {
    punch: Option<Vec<Punch>>,
    shake: Option<Vec<Shake>>,
    pulse: Option<PulsePatch>,
}

/// Ce qu'un appel fait de la pulsation.
#[derive(Debug, Clone)]
enum PulsePatch {
    /// Ces instants, ou aucune pulsation.
    Set(Option<Pulse>),
    /// Les temps forts du clip `music`, à résoudre avant l'écriture.
    Bars {
        /// La force.
        strength: Level<1, 100>,
        /// Le clip de musique.
        music: ClipId,
    },
}

impl MotionParams {
    /// Le changement que l'appel décrit, chaque membre jugé.
    ///
    /// # Errors
    ///
    /// `empty_update` si aucun membre n'est nommé ; `invalid_time` pour
    /// un instant mal écrit ; `invalid_params` pour une force hors bornes,
    /// une durée de tremblement nulle ou `"bars"` sans `music_clip_id` ;
    /// `invalid_id` sur ce dernier.
    pub(in crate::tools::timeline::edit) fn patch(self) -> Result<MotionPatch, ToolError> {
        let punch = self
            .punch
            .map(|all| all.into_iter().map(PunchParams::punch).collect());
        let shake = self
            .shake
            .map(|all| all.into_iter().map(ShakeParams::shake).collect());
        let patch = MotionPatch {
            punch: punch.transpose()?,
            shake: shake.transpose()?,
            pulse: self.pulse.map(PulseParams::patch).transpose()?,
        };
        if patch.punch.is_none() && patch.shake.is_none() && patch.pulse.is_none() {
            return Err(tool_error(EMPTY_UPDATE, "motion sans membre à changer"));
        }
        Ok(patch)
    }
}

impl PunchParams {
    fn punch(self) -> Result<Punch, ToolError> {
        Ok(Punch {
            at: time::read(&self.at, "motion.punch.at")?,
            strength: strength(self.strength, PUNCH, "punch")?,
        })
    }
}

impl ShakeParams {
    fn shake(self) -> Result<Shake, ToolError> {
        let duration = time::read(&self.duration, "motion.shake.duration")?;
        if duration.num() <= 0 {
            return Err(refused(
                "shake.duration",
                "un tremblement dure un temps positif",
            ));
        }
        Ok(Shake {
            at: time::read(&self.at, "motion.shake.at")?,
            duration,
            strength: strength(self.strength, SHAKE, "shake")?,
        })
    }
}

impl PulseParams {
    fn patch(self) -> Result<PulsePatch, ToolError> {
        let strength = strength(self.strength, PULSE, "pulse")?;
        match (self.at, self.music_clip_id) {
            (PulseAt::Word(Bars::Bars), Some(music)) => Ok(PulsePatch::Bars {
                strength,
                music: ids::read(&music, "motion.pulse.music_clip_id")?,
            }),
            (PulseAt::Word(Bars::Bars), None) => Err(refused(
                "pulse.music_clip_id",
                "\"bars\" suit les temps forts d'un clip de musique, qu'il faut nommer",
            )),
            (PulseAt::Instants(texts), _) => {
                let at = texts
                    .iter()
                    .map(|text| time::read(text, "motion.pulse.at"))
                    .collect::<Result<Vec<Timecode>, _>>()?;
                Ok(PulsePatch::Set(
                    (!at.is_empty()).then_some(Pulse { strength, at }),
                ))
            }
        }
    }
}

impl MotionPatch {
    /// La force et le clip de musique d'une pulsation sur des temps
    /// forts, encore à résoudre.
    pub(in crate::tools::timeline::edit) const fn bars(&self) -> Option<(Level<1, 100>, ClipId)> {
        match self.pulse {
            Some(PulsePatch::Bars { strength, music }) => Some((strength, music)),
            _ => None,
        }
    }

    /// Ce changement, sa pulsation résolue en `pulse`.
    pub(in crate::tools::timeline::edit) fn beating(self, pulse: Pulse) -> Self {
        Self {
            pulse: Some(PulsePatch::Set(Some(pulse))),
            ..self
        }
    }

    /// `base` dont chaque membre nommé par l'appel est remplacé ; une
    /// pulsation sur des temps forts doit être résolue avant (`bars.rs`).
    pub(in crate::tools::timeline::edit) fn over(self, base: Motion) -> Motion {
        let pulse = match self.pulse {
            Some(PulsePatch::Set(pulse)) => pulse,
            Some(PulsePatch::Bars { .. }) | None => base.pulse,
        };
        Motion {
            punch: self.punch.unwrap_or(base.punch),
            shake: self.shake.unwrap_or(base.shake),
            pulse,
        }
    }
}

/// La force `given` du membre `name`, ou `default`, bornée.
fn strength(given: Option<i32>, default: i32, name: &str) -> Result<Level<1, 100>, ToolError> {
    Level::new(given.unwrap_or(default))
        .map_err(|refusal| refused(&format!("{name}.strength"), &refusal.to_string()))
}

/// Le refus `invalid_params` du membre `name` de `motion`.
fn refused(name: &str, why: &str) -> ToolError {
    tool_error(INVALID_PARAMS, format!("motion.{name} : {why}"))
        .with_details(json!({ "parameter": format!("motion.{name}") }))
}
