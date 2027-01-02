//! Transition : un fondu sur la coupe entre deux clips adjacents d'une piste.
//!
//! La transition ne connaît pas ses clips : c'est la piste qui la pose sur
//! une coupe ([`Track::set_transition`](crate::Track::set_transition)) et
//! qui la retire avec l'un des deux clips. Le rendu la traduit en `xfade` et
//! `acrossfade` (SV-075) ; rien ici ne dépend d'un filtre.
//!
//! **Où le mélange tombe : [`Transition::footprint`], et nulle part
//! ailleurs.** Une transition ne porte qu'une forme et une durée `D` ; la
//! répartition de `D` autour de sa coupe `C` est une règle métier, et elle
//! s'écrit ici. Elle est `[C − D/2, C + D/2)` — à cheval, la moitié de
//! chaque côté. Ses deux lecteurs sont des adaptateurs : l'export OTIO
//! (`svarog_project`), qui en tire `in_offset` et `out_offset`, et le
//! compilateur de rendu (`svarog_render`), qui en tire l'`offset` de son
//! `xfade` **et ses deux poignées**. Aucun des deux ne la recalcule : une
//! seule écriture, sans quoi le même projet ne se montrerait pas dans un
//! autre logiciel comme Svarog le rend.
//!
//! **L'emprise est centrée ; ce que le spectateur voit ne l'est pas
//! toujours.** C'est un fait sur le **temps** qu'occupe le mélange, et il
//! vaut pour toutes les formes ([`TransitionKind`], `kind.rs`). Il ne
//! dit rien de la courbe : un [`TransitionKind::CrossFade`] est à moitié fait sur la coupe, mais un
//! `DipToBlack` ou un `DipToWhite` y est déjà en train de **remonter** —
//! mesuré sur ffmpeg 9.0.1, le noir plein tombe au premier cinquième de
//! l'emprise, et sur la coupe le pixel central vaut déjà `(0, 75, 0)`.
//! Le rendu le garde (`render/tests/transitions/dips.rs`) ; l'écart est
//! consigné, non corrigé.

use serde::{Deserialize, Serialize};

use crate::error::Error;
use crate::range::TimeRange;
use crate::ratio::Ratio;
use crate::timecode::Timecode;

mod kind;

pub use kind::{ExtensionTransition, TransitionKind};

/// Fondu posé sur une coupe : `duration` secondes de mélange entre le clip
/// sortant et le clip entrant.
///
/// Les champs sont publics ; les règles sont celles de la pose
/// ([`Track::set_transition`](crate::Track::set_transition)) : la durée est
/// strictement positive et n'excède la durée timeline d'aucun des deux clips.
///
/// ```
/// use std::num::NonZeroU32;
///
/// use svarog_timeline::{
///     Clip, Error, FrameRate, Ratio, TimeRange, Timecode, Timeline, TimelineSettings, TrackKind,
///     Transition, TransitionKind,
/// };
///
/// # fn main() -> Result<(), Error> {
/// let time_base = NonZeroU32::new(48_000).ok_or(Error::ZeroDenominator)?;
/// let settings = TimelineSettings::new(time_base, FrameRate::FPS_25, (1_920, 1_080))?;
/// let mut timeline = Timeline::new(settings);
/// let video = timeline.add_track(TrackKind::Video, "V1")?;
/// // Un clip de 2 s puis un clip de 3 s : une coupe en 2 s.
/// let mut clips = Vec::new();
/// for (at, seconds) in [(0, 2), (2, 3)] {
///     let clip = Clip {
///         id: timeline.fresh()?,
///         media: timeline.fresh()?,
///         source: TimeRange::new(Timecode::new(0, 1)?, Timecode::new(seconds, 1)?)?,
///         position: Timecode::new(at, 1)?,
///         speed: Ratio::default(),
///         enabled: true,
///         volume: svarog_timeline::Volume::UNITY,
///         fade_in: Timecode::ZERO,
///         fade_out: Timecode::ZERO,
///         pan: svarog_timeline::Pan::CENTER,
///         effects: svarog_timeline::ClipEffects::NEUTRAL,
///         transform: svarog_timeline::Transform::IDENTITY,
///         color: svarog_timeline::ColorGrade::NEUTRAL,
///         motion: svarog_timeline::Motion::STILL,
///         video_effects: svarog_timeline::VideoEffects::NEUTRAL,
///         reverse: false,
///         freeze: false,
///         extension_effects: Vec::new(),
///         stabilization: svarog_timeline::Stabilization::OFF,
///     };
///     clips.push(clip.id);
///     timeline.add_clip(video, clip)?;
/// }
/// let cut = Timecode::new(2, 1)?;
/// let track = timeline.track_mut(video).ok_or(Error::UnknownTrack { track: video })?;
/// let fade = Transition {
///     kind: TransitionKind::CrossFade,
///     duration: Timecode::new(1, 2)?,
/// };
/// track.set_transition(cut, fade.clone())?;
/// assert_eq!(track.transition_at(cut), Some(&fade));
/// // Le mélange est à cheval sur la coupe : un quart de seconde de chaque côté.
/// let reach = TimeRange::new(Timecode::new(7, 4)?, Timecode::new(1, 2)?)?;
/// assert_eq!(fade.footprint(cut)?, reach);
/// // Plus longue que le plus court des deux clips : refus, la pose d'avant reste.
/// let too_long = Transition { duration: Timecode::new(3, 1)?, ..fade };
/// let refused = track.set_transition(cut, too_long);
/// assert!(matches!(refused, Err(Error::TransitionTooLong { .. })));
/// // La transition part avec l'un de ses deux clips.
/// assert!(timeline.remove_clip(clips[1]).is_some());
/// let track = timeline.track(video).ok_or(Error::UnknownTrack { track: video })?;
/// assert_eq!(track.transition_at(cut), None);
/// # Ok(())
/// # }
/// ```
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
#[cfg_attr(feature = "schema", derive(schemars::JsonSchema))]
pub struct Transition {
    /// Forme du fondu.
    pub kind: TransitionKind,
    /// Durée du mélange, en secondes de la timeline.
    pub duration: Timecode,
}

impl Transition {
    /// L'emprise du mélange autour de la coupe `cut` : `[cut − D/2,
    /// cut + D/2)`.
    ///
    /// La seule écriture de la convention (en-tête du module). Elle dit
    /// aussi ce qu'un fondu coûte en matériau, et c'est l'intervalle
    /// rendu — non `D/2` — que ses lecteurs en tirent : `cut − start`
    /// avant le point d'entrée de l'entrant, `end − cut` après le point
    /// de sortie du sortant. Les deux sont égaux tant que la convention
    /// est centrée, et aucun adaptateur ne le suppose. Rien ici ne
    /// vérifie que les clips aient ce matériau — le domaine ne connaît
    /// pas leurs médias ; c'est à qui rend de le juger.
    ///
    /// L'emprise est **temporelle**. Où la courbe d'une forme atteint son
    /// point remarquable n'en découle pas : voir l'en-tête du module.
    ///
    /// # Errors
    ///
    /// [`Error::EmptyRange`] sur une durée nulle ou négative, que
    /// [`Track::set_transition`](crate::Track::set_transition) refuse mais
    /// qu'un fichier relu sans ses règles peut porter
    /// (`track/repair.rs`) ; [`Error::Overflow`] si une borne sort de
    /// l'étendue de [`Timecode`].
    pub fn footprint(&self, cut: Timecode) -> Result<TimeRange, Error> {
        let half = self.duration.checked_mul_ratio(Ratio::HALF)?;
        let start = cut.checked_sub(half)?;
        TimeRange::new(start, self.duration)
    }
}

#[cfg(test)]
mod tests {
    use std::error::Error as StdError;

    use super::*;

    type TestResult = Result<(), Box<dyn StdError>>;

    #[test]
    fn json_names_both_fields_and_round_trips() -> TestResult {
        let transition = Transition {
            kind: TransitionKind::CrossFade,
            duration: Timecode::new(1, 2)?,
        };
        let json = serde_json::to_string(&transition)?;
        assert_eq!(json, r#"{"kind":"CrossFade","duration":"1/2"}"#);
        assert_eq!(serde_json::from_str::<Transition>(&json)?, transition);
        Ok(())
    }

    /// Un fondu de `num/den` secondes.
    fn fade(num: i64, den: u32) -> Result<Transition, Error> {
        Ok(Transition {
            kind: TransitionKind::CrossFade,
            duration: Timecode::new(num, den)?,
        })
    }

    /// L'emprise écrite `[start, end)`, ou le refus : les deux se lisent
    /// dans la même assertion.
    fn reach(fade: &Transition, cut: (i64, u32)) -> Result<String, Error> {
        let cut = Timecode::new(cut.0, cut.1)?;
        Ok(match fade.footprint(cut) {
            Ok(reach) => format!("{reach:?}"),
            Err(refusal) => refusal.to_string(),
        })
    }

    #[test]
    fn footprint_is_centred_on_the_cut() -> TestResult {
        // La fixture du rendu : une demi-seconde sur la coupe de 2 s.
        assert_eq!(reach(&fade(1, 2)?, (2, 1))?, "[7/4, 9/4)");
        // Une durée hors de la grille des trames ne s'y ramène pas.
        assert_eq!(reach(&fade(1, 3)?, (2, 1))?, "[11/6, 13/6)");
        // La coupe est le milieu : autant avant qu'après.
        let fade = fade(2, 1)?;
        let footprint = fade.footprint(Timecode::new(5, 1)?)?;
        assert_eq!(
            footprint.start().checked_sub(Timecode::new(4, 1)?)?,
            Timecode::new(0, 1)?
        );
        assert_eq!(footprint.end(), Timecode::new(6, 1)?);
        Ok(())
    }

    #[test]
    fn footprint_of_a_non_positive_duration_is_refused() -> TestResult {
        // `set_transition` refuse cette durée ; un fichier relu sans ses
        // règles la porte, et `repair` la raccourcit ou la retire.
        assert_eq!(
            reach(&fade(0, 1)?, (2, 1))?,
            "intervalle vide : durée 0/1 s"
        );
        assert_eq!(
            reach(&fade(-1, 2)?, (2, 1))?,
            "intervalle vide : durée -1/2 s"
        );
        Ok(())
    }

    #[test]
    fn a_footprint_beyond_the_type_is_an_overflow() -> TestResult {
        let refused = fade(1, 1)?.footprint(Timecode::new(i64::MIN, 1)?);
        assert!(
            matches!(refused, Err(Error::Overflow { .. })),
            "{refused:?}"
        );
        Ok(())
    }

    #[test]
    fn json_refuses_a_float_duration_and_an_unknown_field() {
        let refused = |json: &str| {
            serde_json::from_str::<Transition>(json).map_err(|error| error.to_string())
        };
        assert_eq!(
            refused(r#"{"kind":"CrossFade","duration":0.5}"#)
                .map_err(|message| message.starts_with("invalid type: floating point")),
            Err(true),
            "la durée est une fraction, jamais un flottant"
        );
        assert_eq!(
            refused(r#"{"kind":"CrossFade","duration":"1/2","easing":"linear"}"#)
                .map_err(|message| message.starts_with("unknown field `easing`")),
            Err(true),
            "un champ inconnu n'est pas ignoré en silence"
        );
    }
}
