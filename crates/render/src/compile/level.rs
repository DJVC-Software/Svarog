//! Le son propre d'un clip (SV-391) : son volume, et ses fondus d'entrée
//! et de sortie, posés sur la branche audio de chaque pièce qu'il joue.
//!
//! ```text
//! [a5]volume=volume=0.50[a6];
//! [a6]afade=t=in:st=0:d=0.5:silence=0.5:unity=1[a7]
//! ```
//!
//! Le panoramique du clip suit son volume, et s'enchaîne à celui de sa
//! piste (SV-413, `pan.rs`) ; ses effets précèdent son volume (SV-414,
//! `effects.rs`).
//!
//! Le gain du clip s'ajoute à celui de sa piste (`audio.rs`, `leveled`) :
//! deux nœuds `volume` en chaîne multiplient leurs gains. Aucun nœud pour
//! un clip à 100 % sans fondu : un montage sans réglage garde le graphe
//! qu'il avait.
//!
//! **Un fondu se coupe aux pièces.** Le rendu découpe la timeline en pièces
//! (`Timeline::segments`) : une musique sous trois plans en joue trois, et
//! son fondu de sortie peut commencer dans l'une et finir dans l'autre.
//! Chaque branche ne pose donc que la part de la rampe qu'elle couvre, ses
//! gains de début et de fin tirés de la même droite : `silence` et `unity`
//! d'`afade` (ffmpeg ≥ 6) en sont les deux bouts. Le gain est une fraction
//! exacte du temps, écrite à six décimales, comme les instants (`time.rs`).
//!
//! **Les poignées d'une transition sont hors du clip** et tombent donc hors
//! de ses fondus : un fondu d'entrée commence au début du clip, et la tête
//! que le mélange lit avant lui est muette. C'est ce que l'humain a demandé
//! en posant les deux, et le mélange reste correct.
//!
//! `afade` écrit toujours son `d` : sans lui, ffmpeg prend
//! `nb_samples=44100`, une seconde à 44,1 kHz qu'on n'a pas demandée. Une
//! part plus courte qu'une microseconde ne s'écrit pas.

use svarog_timeline::{Clip, TimeRange, Timecode};

use crate::domain::Error;
use crate::graph::AudioLabel;

use super::fade::Part;
use super::time::seconds;
use super::{Builder, overflow};

/// La part d'une rampe qu'une branche joue, dans le temps de la branche.
#[derive(Debug, PartialEq, Eq)]
struct Ramp {
    /// `in` pour une montée, `out` pour une descente.
    direction: &'static str,
    /// Début de la part, en secondes depuis le début de la branche.
    start: String,
    /// Durée de la part, en secondes.
    duration: String,
    /// Gain du bout muet de la part : son début pour une montée, sa fin
    /// pour une descente — le nom qu'`afade` lui donne.
    silence: String,
    /// Gain de son bout plein.
    unity: String,
}

impl Builder<'_> {
    /// `[label]`, la branche de `clip` sur `part`, à son volume et sous la
    /// part de ses fondus que la branche couvre.
    ///
    /// # Errors
    ///
    /// [`Error::TimeOverflow`] si une borne sort de l'étendue de
    /// [`Timecode`].
    pub(super) fn sounded(
        &mut self,
        clip: &Clip,
        part: Part,
        label: AudioLabel,
    ) -> Result<AudioLabel, Error> {
        let affected = self.affected(&clip.effects, label);
        let mut sounded = self.added_audio(clip, affected, branch(part)?.duration())?;
        if !clip.volume.is_unity() {
            let gain = clip.volume.to_string();
            sounded = self.audio_node("volume", [("volume", gain)], sounded);
        }
        sounded = self.panned(clip.pan, sounded);
        for ramp in ramps(clip, branch(part)?)? {
            let args = [
                ("t", ramp.direction.to_owned()),
                ("st", ramp.start),
                ("d", ramp.duration),
                ("silence", ramp.silence),
                ("unity", ramp.unity),
            ];
            sounded = self.audio_node("afade", args, sounded);
        }
        Ok(sounded)
    }
}

/// Les instants de piste que la branche de `part` couvre, poignées
/// comprises.
fn branch(part: Part) -> Result<TimeRange, Error> {
    let start = match part.head {
        Some(head) => part.range.start().checked_sub(head).map_err(overflow)?,
        None => part.range.start(),
    };
    TimeRange::new(start, part.duration()?).map_err(overflow)
}

/// Les parts des fondus de `clip` que `branch` couvre : la montée, puis la
/// descente.
fn ramps(clip: &Clip, branch: TimeRange) -> Result<Vec<Ramp>, Error> {
    let played = clip.timeline_range().map_err(overflow)?;
    let mut ramps = Vec::new();
    if clip.fade_in.num() > 0 {
        let rise = TimeRange::new(played.start(), clip.fade_in).map_err(overflow)?;
        ramps.extend(ramp("in", rise, branch)?);
    }
    if clip.fade_out.num() > 0 {
        let start = played.end().checked_sub(clip.fade_out).map_err(overflow)?;
        let fall = TimeRange::new(start, clip.fade_out).map_err(overflow)?;
        ramps.extend(ramp("out", fall, branch)?);
    }
    Ok(ramps)
}

/// La part de la rampe `window` que `branch` couvre, ou rien.
fn ramp(
    direction: &'static str,
    window: TimeRange,
    branch: TimeRange,
) -> Result<Option<Ramp>, Error> {
    let first = window.start().max(branch.start());
    let last = window.end().min(branch.end());
    if last <= first {
        return Ok(None);
    }
    let duration = seconds(last.checked_sub(first).map_err(overflow)?)?;
    if duration == "0" {
        return Ok(None);
    }
    // Le long de la rampe, la part faite de `window` : le gain d'une
    // montée, et le complément de celui d'une descente.
    let done = |at: Timecode| -> Result<String, Error> {
        let part = at.checked_sub(window.start()).map_err(overflow)?;
        Ok(gain(part, window.duration()))
    };
    let left = |at: Timecode| -> Result<String, Error> {
        let part = window.end().checked_sub(at).map_err(overflow)?;
        Ok(gain(part, window.duration()))
    };
    let (silence, unity) = if direction == "in" {
        (done(first)?, done(last)?)
    } else {
        (left(last)?, left(first)?)
    };
    Ok(Some(Ramp {
        direction,
        start: seconds(first.checked_sub(branch.start()).map_err(overflow)?)?,
        duration,
        silence,
        unity,
    }))
}

/// `part ÷ whole`, de `0` à `1`, à la microunité la plus proche, sans
/// zéro de trop : `0.5`, `1`, `0.333333`.
fn gain(part: Timecode, whole: Timecode) -> String {
    const MICROS: i128 = 1_000_000;
    let num = i128::from(part.num()) * i128::from(whole.den().get());
    let den = i128::from(whole.num()) * i128::from(part.den().get());
    if den <= 0 {
        return "0".to_owned();
    }
    let micros = ((num * MICROS * 2 + den) / (den * 2)).clamp(0, MICROS);
    let whole_part = micros / MICROS;
    let fraction = micros % MICROS;
    if fraction == 0 {
        return whole_part.to_string();
    }
    let digits = format!("{fraction:06}");
    format!("{whole_part}.{}", digits.trim_end_matches('0'))
}

#[cfg(test)]
mod tests {
    use std::error::Error as StdError;

    use svarog_timeline::{ClipId, IdGen, MediaId, Ratio};

    use super::*;

    type TestResult = Result<(), Box<dyn StdError>>;

    fn at(num: i64, den: u32) -> Result<Timecode, Box<dyn StdError>> {
        Ok(Timecode::new(num, den)?)
    }

    /// Quatre secondes posées à 1 s, fondu d'entrée d'une seconde, de
    /// sortie de deux.
    fn faded() -> Result<Clip, Box<dyn StdError>> {
        let mut ids = IdGen::new();
        let id: ClipId = ids.fresh()?;
        let media: MediaId = ids.fresh()?;
        Ok(Clip {
            id,
            media,
            source: TimeRange::new(at(0, 1)?, at(4, 1)?)?,
            position: at(1, 1)?,
            speed: Ratio::default(),
            enabled: true,
            volume: svarog_timeline::Volume::UNITY,
            fade_in: at(1, 1)?,
            fade_out: at(2, 1)?,
            pan: svarog_timeline::Pan::CENTER,
            effects: svarog_timeline::ClipEffects::NEUTRAL,
            transform: svarog_timeline::Transform::IDENTITY,
            color: svarog_timeline::ColorGrade::NEUTRAL,
            motion: svarog_timeline::Motion::STILL,
            video_effects: svarog_timeline::VideoEffects::NEUTRAL,
            reverse: false,
            freeze: false,
            extension_effects: Vec::new(),
            stabilization: svarog_timeline::Stabilization::OFF,
        })
    }

    fn written(ramp: &Ramp) -> [&str; 5] {
        [
            ramp.direction,
            &ramp.start,
            &ramp.duration,
            &ramp.silence,
            &ramp.unity,
        ]
    }

    #[test]
    fn a_branch_over_the_whole_clip_plays_both_ramps_whole() -> TestResult {
        let ramps = ramps(&faded()?, TimeRange::new(at(1, 1)?, at(4, 1)?)?)?;
        let ramps: Vec<_> = ramps.iter().map(written).collect();
        assert_eq!(
            ramps,
            [["in", "0", "1", "0", "1"], ["out", "2", "2", "0", "1"]]
        );
        Ok(())
    }

    #[test]
    fn a_branch_that_starts_inside_a_ramp_starts_at_the_gain_reached_there() -> TestResult {
        let ramps = ramps(&faded()?, TimeRange::new(at(4, 1)?, at(1, 1)?)?)?;
        let ramps: Vec<_> = ramps.iter().map(written).collect();
        assert_eq!(ramps, [["out", "0", "1", "0", "0.5"]]);
        Ok(())
    }

    #[test]
    fn a_branch_that_ends_inside_a_ramp_ends_at_the_gain_reached_there() -> TestResult {
        let ramps = ramps(&faded()?, TimeRange::new(at(0, 1)?, at(3, 2)?)?)?;
        let ramps: Vec<_> = ramps.iter().map(written).collect();
        assert_eq!(ramps, [["in", "1", "0.5", "0", "0.5"]]);
        Ok(())
    }

    #[test]
    fn a_branch_between_the_ramps_has_none() -> TestResult {
        let ramps = ramps(&faded()?, TimeRange::new(at(2, 1)?, at(1, 1)?)?)?;
        assert_eq!(ramps, []);
        Ok(())
    }

    #[test]
    fn a_gain_is_written_exact_to_six_decimals() -> TestResult {
        assert_eq!(gain(at(1, 3)?, at(1, 1)?), "0.333333");
        assert_eq!(gain(at(2, 3)?, at(1, 1)?), "0.666667");
        assert_eq!(gain(at(3, 4)?, at(3, 2)?), "0.5");
        Ok(())
    }
}
