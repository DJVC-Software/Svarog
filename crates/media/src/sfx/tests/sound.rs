//! Ce que chaque bruitage vaut, mesuré sur ses échantillons : sa durée,
//! sa crête, ses bords sans clic, et la signature de sa famille — un boom
//! grave qui s'éteint, un whoosh dont la bande balaie, un ding tonal.
//!
//! Les bornes sont écrites ici, à la main, d'après ce qu'un monteur
//! attend d'un tel son ; jamais lues des recettes.

use super::NAMES;
use crate::sfx::dsp::{Biquad, Shape};
use crate::sfx::generated;

/// Les échantillons d'une variante, normés de -1 à 1.
fn pcm(name: &str, rank: u32) -> Vec<f64> {
    let bytes = generated(name, rank).unwrap_or_default();
    assert!(bytes.len() > 44, "{name}-{rank} : aucun échantillon");
    assert_eq!(&bytes[..4], b"RIFF");
    bytes[44..]
        .as_chunks::<2>()
        .0
        .iter()
        .map(|pair| f64::from(i16::from_le_bytes(*pair)) / 32_768.0)
        .collect()
}

fn seconds(sound: &[f64]) -> f64 {
    f64::from(u32::try_from(sound.len()).unwrap_or(u32::MAX)) / 48_000.0
}

fn rms(part: &[f64]) -> f64 {
    let sum: f64 = part.iter().map(|x| x * x).sum();
    (sum / f64::from(u32::try_from(part.len().max(1)).unwrap_or(1))).sqrt()
}

/// Les passages par zéro par seconde de `part` : deux fois la fréquence
/// d'un son étroit, et la couleur d'un bruit filtré.
fn crossings(part: &[f64]) -> f64 {
    let count = part
        .windows(2)
        .filter(|pair| (pair[0] < 0.0) != (pair[1] < 0.0))
        .count();
    f64::from(u32::try_from(count).unwrap_or(u32::MAX)) / seconds(part)
}

/// La tranche de `sound` entre les parts `from` et `to` de sa durée.
fn span(sound: &[f64], from: f64, to: f64) -> &[f64] {
    let at = |part: f64| {
        let index = (part * seconds(sound) * 48_000.0).round();
        (0..sound.len())
            .find(|&i| f64::from(u32::try_from(i).unwrap_or(0)) >= index)
            .unwrap_or(sound.len())
    };
    &sound[at(from)..at(to)]
}

/// La part de l'énergie sous `hz`, par un passe-bas du quatrième ordre.
fn below(sound: &[f64], hz: f64) -> f64 {
    let (mut first, mut second) = (
        Biquad::new(Shape::Low, hz, 0.7),
        Biquad::new(Shape::Low, hz, 0.7),
    );
    let low: Vec<f64> = sound.iter().map(|&x| second.run(first.run(x))).collect();
    (rms(&low) / rms(sound)).powi(2)
}

/// La plus forte autocorrélation normée de `part` entre 400 et 2 400 Hz,
/// le grave retiré d'abord, qui corrèle à tout retard court : près de 1
/// pour un son à hauteur, près de 0 pour un bruit.
fn tonality(part: &[f64]) -> f64 {
    let mut high = Biquad::new(Shape::High, 400.0, 0.7);
    let part: Vec<f64> = part.iter().map(|&x| high.run(x)).collect();
    let energy: f64 = part.iter().map(|x| x * x).sum();
    (20..120)
        .map(|lag| {
            part.iter()
                .zip(&part[lag..])
                .map(|(a, b)| a * b)
                .sum::<f64>()
                / energy
        })
        .fold(0.0, f64::max)
}

/// LE CRITÈRE : chaque son dure ce qu'un tel bruitage dure.
#[test]
fn every_sound_lasts_what_its_family_lasts() {
    let bounds: [(f64, f64); 15] = [
        (0.5, 1.8),
        (1.0, 3.2),
        (0.03, 0.4),
        (1.2, 4.2),
        (1.2, 3.6),
        (0.3, 1.2),
        (0.6, 2.2),
        (0.08, 0.6),
        (1.5, 4.0),
        (2.0, 3.8),
        (0.4, 1.4),
        (0.9, 2.6),
        (0.25, 1.3),
        (0.25, 1.1),
        (0.5, 2.0),
    ];
    for (name, (shortest, longest)) in NAMES.into_iter().zip(bounds) {
        for rank in 1..=4 {
            let length = seconds(&pcm(name, rank));
            assert!(
                (shortest..=longest).contains(&length),
                "{name}-{rank} : {length:.3} s"
            );
        }
    }
}

/// Chaque son a sa crête à -1 dBFS, à un pas de quantification près.
#[test]
fn every_sound_peaks_at_minus_one_dbfs() {
    for name in NAMES {
        for rank in 1..=4 {
            let peak = pcm(name, rank)
                .iter()
                .fold(0.0_f64, |peak, x| peak.max(x.abs()));
            let db = 20.0 * peak.log10();
            assert!((db + 1.0).abs() < 0.01, "{name}-{rank} : {db:.3} dBFS");
        }
    }
}

/// Aucun son ne commence ni ne finit sur un saut : premier et dernier
/// échantillons nuls, et les huit qui les bordent sous 10 % de la pleine
/// échelle.
#[test]
fn no_sound_clicks_at_its_start_or_its_end() {
    for name in NAMES {
        for rank in 1..=4 {
            let sound = pcm(name, rank);
            let (head, tail) = (&sound[..8], &sound[sound.len() - 8..]);
            assert!(
                sound[0].abs() < 1e-3 && tail[7].abs() < 1e-3,
                "{name}-{rank} : bord non nul"
            );
            let edge = head.iter().chain(tail).fold(0.0_f64, |m, x| m.max(x.abs()));
            assert!(edge < 0.1, "{name}-{rank} : {edge:.3} aux bords");
        }
    }
}

/// Un boom a l'essentiel de son énergie sous 120 Hz, et s'éteint.
#[test]
fn a_boom_is_low_and_decays() {
    for rank in 1..=4 {
        let boom = pcm("boom", rank);
        let low = below(&boom, 120.0);
        let (start, end) = (rms(span(&boom, 0.0, 0.2)), rms(span(&boom, 0.7, 1.0)));
        assert!(low > 0.8, "boom-{rank} : {low:.2} sous 120 Hz");
        assert!(start > 6.0 * end, "boom-{rank} : {start:.3} puis {end:.3}");
    }
}

/// Un whoosh est un bruit dont la bande monte vers l'aigu au plus près :
/// plus de passages par zéro au milieu qu'à l'approche. La retombée se lit
/// mal ainsi, la queue de la salle y mêlant ses aigus.
#[test]
fn a_whoosh_sweeps_up_as_it_passes() {
    for rank in 1..=4 {
        let whoosh = pcm("whoosh", rank);
        let edges = crossings(span(&whoosh, 0.0, 0.15));
        let middle = crossings(span(&whoosh, 0.4, 0.6));
        assert!(
            middle > 1.5 * edges,
            "whoosh-{rank} : {middle:.0} au milieu, {edges:.0} à l'approche"
        );
        assert!(
            tonality(span(&whoosh, 0.4, 0.6)) < 0.6,
            "whoosh-{rank} : trop tonal"
        );
    }
}

/// Un riser monte, un downlifter descend.
#[test]
fn a_riser_rises_and_a_downlifter_falls() {
    for rank in 1..=4 {
        let riser = pcm("riser", rank);
        let falling = pcm("downlifter", rank);
        let (early, late) = (
            crossings(span(&riser, 0.1, 0.3)),
            crossings(span(&riser, 0.75, 0.95)),
        );
        assert!(
            late > 2.0 * early,
            "riser-{rank} : {early:.0} puis {late:.0}"
        );
        let (early, late) = (
            crossings(span(&falling, 0.0, 0.2)),
            crossings(span(&falling, 0.5, 0.7)),
        );
        assert!(
            early > 2.0 * late,
            "downlifter-{rank} : {early:.0} puis {late:.0}"
        );
    }
}

/// Un ding sonne une note ; une friture n'en sonne pas.
#[test]
fn a_ding_is_tonal_and_a_sizzle_is_not() {
    for rank in 1..=4 {
        let ding = tonality(span(&pcm("ding", rank), 0.05, 0.25));
        let sizzle = tonality(span(&pcm("sizzle", rank), 0.2, 0.5));
        assert!(ding > 0.7, "ding-{rank} : {ding:.2}");
        assert!(sizzle < 0.4, "sizzle-{rank} : {sizzle:.2}");
    }
}
