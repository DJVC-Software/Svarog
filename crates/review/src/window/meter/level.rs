//! Le niveau d'une piste à la tête de lecture (SV-413), lu dans la forme
//! d'onde que la timeline a déjà (`media_analyze` `waveform`, SV-395).
//!
//! **Une approximation, dite comme telle** : le seau des pics sous la tête
//! de lecture, au volume et au panoramique du clip et de sa piste. Ni les
//! fondus, ni la somme réelle de deux sons, ni ce que l'encodeur en fait
//! n'y entrent ; le son de la lecture ne traverse pas la fenêtre (SV-366)
//! et n'expose aucun niveau mesuré. Le vumètre dit l'ordre de grandeur, et
//! la saturation probable, pas la vérité du rendu.
//!
//! On n'entend que ce que le rendu entend : une piste qui porte du son,
//! pas muette, et en solo dès qu'une piste qui sonne l'est.

use egui::Ui;
use svarog_timeline::{Ratio, Timecode, TrackKind};

use super::super::strip::{seconds, waved};
use crate::album::Album;
use crate::domain::{Block, Lane, Peak, Scene};

/// Un niveau en amplitude, `1` à la pleine échelle : sa crête et son
/// énergie.
#[derive(Debug, Clone, Copy, Default, PartialEq)]
pub(in crate::window) struct Level {
    pub(in crate::window) peak: f32,
    pub(in crate::window) rms: f32,
}

/// Ce qu'une piste sonne à un instant : son niveau après son volume, et
/// sa part du canal gauche et du droit après son panoramique.
#[derive(Debug, Clone, Copy, PartialEq)]
pub(in crate::window) struct Sounding {
    pub(in crate::window) own: Level,
    pub(in crate::window) sides: [Level; 2],
}

/// Vrai si le son de `lane` entre au mélange parmi `lanes`.
pub(in crate::window) fn heard(lanes: &[Lane], lane: &Lane) -> bool {
    let sounds = |lane: &Lane| matches!(lane.kind, TrackKind::Video | TrackKind::Audio);
    if !sounds(lane) || lane.muted {
        return false;
    }
    lane.solo || !lanes.iter().any(|other| sounds(other) && other.solo)
}

/// Ce que `lane` de `scene` sonne en `at`, d'après les pics de l'album ;
/// `None` si on ne l'entend pas, si rien n'y joue ou si les pics manquent.
pub(in crate::window) fn sounding(
    ui: &Ui,
    (scene, album): (&Scene, &Album),
    lane: &Lane,
    at: Timecode,
) -> Option<Sounding> {
    if !heard(scene.lanes(), lane) {
        return None;
    }
    let block = lane
        .clips
        .items()
        .iter()
        .find(|block| block.span.contains(at))?;
    let (peaks, per_bucket) = waved(ui, (scene, album), block.media.as_deref()?)?;
    let peak = under(block, at, (&peaks, per_bucket))?;
    let sound = block.sound.unwrap_or_default();
    let gain = f32::from(sound.volume) / 100.0 * f32::from(lane.volume) / 100.0;
    let own = Level {
        peak: f32::from(peak.max.unsigned_abs().max(peak.min.unsigned_abs())) / 1_000.0 * gain,
        rms: f32::from(peak.rms.max(0).unsigned_abs()) / 1_000.0 * gain,
    };
    let [clip, track] = [balance(sound.pan), balance(lane.pan)];
    let side = |rank: usize| {
        let gain = clip[rank] * track[rank];
        Level {
            peak: own.peak * gain,
            rms: own.rms * gain,
        }
    };
    Some(Sounding {
        own,
        sides: [side(0), side(1)],
    })
}

/// Le mélange de `soundings`, canal par canal : les crêtes s'ajoutent,
/// au pire, et les énergies se somment en puissance.
pub(in crate::window) fn mixed(soundings: &[Sounding]) -> [Level; 2] {
    let side = |rank: usize| {
        let peak = soundings.iter().map(|s| s.sides[rank].peak).sum();
        let power: f32 = soundings.iter().map(|s| s.sides[rank].rms.powi(2)).sum();
        Level {
            peak,
            rms: power.sqrt(),
        }
    };
    [side(0), side(1)]
}

/// Le seau de `peaks` sous `at` dans la source de `block`.
fn under(block: &Block, at: Timecode, (peaks, per_bucket): (&[Peak], f64)) -> Option<Peak> {
    let source = block.source?;
    let speed = block.speed.unwrap_or_default();
    let played = seconds(at.checked_sub(block.span.start()).ok()?) * rate(speed);
    let instant = seconds(source.start()) + played;
    let index = (instant / per_bucket.max(f64::MIN_POSITIVE)).floor();
    if !(0.0..1e9).contains(&index) {
        return None;
    }
    #[expect(
        clippy::cast_possible_truncation,
        clippy::cast_sign_loss,
        reason = "un rang borné"
    )]
    peaks.get(index as usize).copied()
}

/// `speed` en flottant, pour l'affichage seulement.
#[expect(clippy::cast_precision_loss, reason = "une vitesse de lecture")]
fn rate(speed: Ratio) -> f64 {
    speed.num() as f64 / f64::from(speed.den().get())
}

/// Le gain du canal gauche puis du droit d'un panoramique `pan`, comme le
/// rendu le pose (`Pan::gains`).
fn balance(pan: i32) -> [f32; 2] {
    #[expect(clippy::cast_precision_loss, reason = "de -100 à 100")]
    let lowered = (100 - pan.abs().min(100)) as f32 / 100.0;
    if pan < 0 {
        [1.0, lowered]
    } else {
        [lowered, 1.0]
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_pan_lowers_only_the_opposite_side() {
        let near = |pan: i32, [left, right]: [f32; 2]| {
            let [l, r] = balance(pan);
            (l - left).abs() < 1e-6 && (r - right).abs() < 1e-6
        };
        assert!(near(0, [1.0, 1.0]));
        assert!(near(-100, [1.0, 0.0]));
        assert!(near(40, [0.6, 1.0]));
    }

    #[test]
    fn the_mix_adds_peaks_and_sums_power() {
        let one = Sounding {
            own: Level::default(),
            sides: [
                Level {
                    peak: 0.3,
                    rms: 0.3,
                },
                Level {
                    peak: 0.0,
                    rms: 0.0,
                },
            ],
        };
        let [left, right] = mixed(&[one, one]);
        assert!((left.peak - 0.6).abs() < 1e-6);
        assert!((left.rms - 0.3 * 2f32.sqrt()).abs() < 1e-6);
        assert_eq!(right, Level::default());
    }
}
