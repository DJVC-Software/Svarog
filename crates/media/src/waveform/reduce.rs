//! Des échantillons aux seaux : du code pur, sans ffmpeg.
//!
//! Les seaux ont la même taille à un échantillon près — les `n mod seaux`
//! premiers en ont un de plus — plutôt qu'un dernier seau qui absorbe le
//! reste : mille seaux sur un média de longueur quelconque se ressemblent
//! tous, et aucun ne pèse jusqu'à deux fois les autres. Jamais plus de
//! seaux que d'échantillons : un seau vide n'a ni minimum ni maximum, il
//! n'est pas rendu.
//!
//! La moyenne des carrés se cumule en `f64` : sur des millions
//! d'échantillons, une somme en `f32` dérive au-delà du pour cent que les
//! tests exigent. Sa racine revient dans l'échelle des échantillons, où
//! `f32` suffit.

use std::num::NonZeroUsize;

use super::Peak;

/// Au plus `buckets` seaux — `min(buckets, échantillons)` — dans l'ordre
/// des échantillons.
pub(super) fn reduce(
    mut samples: impl ExactSizeIterator<Item = f32>,
    buckets: NonZeroUsize,
) -> Vec<Peak> {
    let total = samples.len();
    let buckets = buckets.get().min(total);
    if buckets == 0 {
        return Vec::new();
    }
    let (size, extra) = (total / buckets, total % buckets);
    (0..buckets)
        .map(|index| peak(samples.by_ref().take(size + usize::from(index < extra))))
        .collect()
}

/// Le seau d'au moins un échantillon : `reduce` n'en fait jamais de vide.
fn peak(bucket: impl Iterator<Item = f32>) -> Peak {
    let mut peak = Peak {
        min: f32::INFINITY,
        max: f32::NEG_INFINITY,
        rms: 0.0,
    };
    let mut squares = 0.0_f64;
    let mut count = 0.0_f64;
    for sample in bucket {
        peak.min = peak.min.min(sample);
        peak.max = peak.max.max(sample);
        squares += f64::from(sample) * f64::from(sample);
        count += 1.0;
    }
    #[expect(
        clippy::cast_possible_truncation,
        reason = "une amplitude revient à la précision des échantillons"
    )]
    let rms = (squares / count).sqrt() as f32;
    peak.rms = rms;
    peak
}

#[cfg(test)]
mod tests {
    use super::*;

    type TestResult = Result<(), String>;

    fn buckets(count: usize) -> Result<NonZeroUsize, String> {
        NonZeroUsize::new(count).ok_or_else(|| "zéro seau".to_owned())
    }

    /// `(min, max, rms)` arrondis au millième, comparables sans `float_cmp`.
    fn rounded(peak: Peak) -> (i32, i32, i32) {
        #[expect(clippy::cast_possible_truncation, reason = "millièmes d'amplitude")]
        let thousandths = |value: f32| (value * 1_000.0).round() as i32;
        (
            thousandths(peak.min),
            thousandths(peak.max),
            thousandths(peak.rms),
        )
    }

    fn ramp(len: u16) -> impl ExactSizeIterator<Item = f32> {
        (0..len).map(f32::from)
    }

    #[test]
    fn buckets_have_the_same_size_and_the_first_ones_take_the_remainder() -> TestResult {
        // Dix échantillons 0…9 en quatre seaux : 3, 3, 2, 2.
        let peaks: Vec<_> = reduce(ramp(10), buckets(4)?)
            .into_iter()
            .map(rounded)
            .collect();
        assert_eq!(
            peaks
                .iter()
                .map(|(min, max, _)| (*min, *max))
                .collect::<Vec<_>>(),
            [(0, 2_000), (3_000, 5_000), (6_000, 7_000), (8_000, 9_000)]
        );
        Ok(())
    }

    #[test]
    fn more_buckets_than_samples_gives_one_bucket_per_sample() -> TestResult {
        let peaks: Vec<_> = reduce(ramp(3), buckets(8)?)
            .into_iter()
            .map(rounded)
            .collect();
        assert_eq!(
            peaks,
            [(0, 0, 0), (1_000, 1_000, 1_000), (2_000, 2_000, 2_000)]
        );
        Ok(())
    }

    #[test]
    fn one_bucket_covers_every_sample() -> TestResult {
        let peaks: Vec<_> = reduce(ramp(10), buckets(1)?)
            .into_iter()
            .map(rounded)
            .collect();
        // √((0² + … + 9²) / 10) = √28,5 = 5,338…
        assert_eq!(peaks, [(0, 9_000, 5_339)]);
        Ok(())
    }

    #[test]
    fn no_samples_gives_no_bucket() -> TestResult {
        assert!(reduce(ramp(0), buckets(5)?).is_empty());
        Ok(())
    }

    #[test]
    fn rms_is_the_root_of_the_mean_square_and_min_max_keep_their_sign() -> TestResult {
        let samples = [0.5_f32, -0.5, 0.5, -0.5, 3.0, 4.0];
        let peaks: Vec<_> = reduce(samples.iter().copied(), buckets(2)?)
            .into_iter()
            .map(rounded)
            .collect();
        // √((0,25 × 3) / 3) = 0,5 ; √((9 + 16 + 0,25) / 3) = √8,4166… = 2,901.
        assert_eq!(peaks, [(-500, 500, 500), (-500, 4_000, 2_901)]);
        Ok(())
    }
}
