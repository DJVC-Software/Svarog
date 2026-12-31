//! L'analyse sur des clics synthétiques, sans ffmpeg : le tempo, la place
//! de chaque temps, les temps forts accentués, le silence.

use std::f32::consts::PI;

use svarog_timeline::Timecode;

use super::*;

/// Une trame à 24 i/s, en échantillons à 24 kHz : la tolérance d'un temps.
const FRAME: i64 = 1_000;

/// `seconds` secondes à 24 kHz, un clic (1 kHz qui s'éteint en 20 ms) à
/// chaque instant de `clicks`, en échantillons, d'amplitude `loud` pour
/// ceux de `accents`.
fn clicks(seconds: usize, every: usize, first: usize, accent: usize) -> Vec<f32> {
    let mut samples = vec![0.0_f32; seconds * 24_000];
    let mut at = first;
    let mut rank = 0;
    while at + 480 < samples.len() {
        let loud = if rank % 4 == accent { 1.0 } else { 0.4 };
        for (i, sample) in samples[at..at + 480].iter_mut().enumerate() {
            let t = f32::from(u16::try_from(i).unwrap_or(0)) / 24_000.0;
            *sample = loud * (2.0 * PI * 1_000.0 * t).sin() * (-t / 0.004).exp();
        }
        at += every;
        rank += 1;
    }
    samples
}

/// L'instant en échantillons à 24 kHz, arrondi.
fn samples_of(at: Timecode) -> i64 {
    let (num, den) = (i128::from(at.num()), i128::from(at.den().get()));
    i64::try_from((num * 24_000 * 2 + den) / (2 * den)).unwrap_or(i64::MAX)
}

#[test]
fn clicks_at_120_bpm_give_120_bpm_and_each_beat_within_a_frame() -> Result<(), String> {
    // 120 BPM : un clic toutes les 12 000 échantillons, le premier à 0,25 s.
    let beats = analyze(&clicks(20, 12_000, 6_000, 0));
    let period = beats.period.ok_or("sans tempo")?;
    let bpm = 60.0 * 24_000.0 / f64::from(u32::try_from(samples_of(period)).unwrap_or(0));
    assert!((bpm - 120.0).abs() <= 1.0, "{bpm} BPM");
    assert!(beats.beats.len() >= 38, "{}", beats.beats.len());
    for (rank, beat) in beats.beats.iter().enumerate() {
        let truth = 6_000 + 12_000 * i64::try_from(rank).unwrap_or(0);
        let gap = (samples_of(*beat) - truth).abs();
        assert!(
            gap <= FRAME / 2,
            "temps {rank} à {beat}, {gap} échantillons de {truth}"
        );
    }
    Ok(())
}

#[test]
fn the_bars_are_the_accented_beats() -> Result<(), String> {
    // Le troisième clic de chaque mesure est accentué : les temps forts
    // tombent à 0,25 + 1 s, puis toutes les deux secondes.
    let beats = analyze(&clicks(20, 12_000, 6_000, 2));
    let first = beats.bars.first().ok_or("sans temps fort")?;
    assert!((samples_of(*first) - 30_000).abs() <= FRAME / 2, "{first}");
    let spacing = samples_of(beats.bars[1]) - samples_of(beats.bars[0]);
    assert!((spacing - 48_000).abs() <= FRAME / 2, "{spacing}");
    Ok(())
}

#[test]
fn instants_are_reduced_rationals() {
    let half_second = at_rate(12_000);
    assert_eq!((half_second.num(), half_second.den().get()), (1, 2));
}

#[test]
fn silence_has_no_tempo_and_no_beat() {
    let beats = analyze(&vec![0.0; 10 * 24_000]);
    assert_eq!(beats.period, None);
    assert!(beats.beats.is_empty() && beats.bars.is_empty() && beats.surges.is_empty());
}
