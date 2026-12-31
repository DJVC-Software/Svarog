//! La mise au propre d'un son enregistré qu'on range dans la bibliothèque
//! (SV-489) : ses silences de début et de fin coupés, ses bords fondus là
//! où la coupe tombe, sa crête ramenée à -1 dBFS, comme un bruitage généré.
//!
//! **Le seuil du silence : -60 dB sous la crête du son.** Une trame (un
//! échantillon par canal) est audible dès qu'un de ses canaux dépasse un
//! millième de la crête. Relatif plutôt qu'absolu : la crête est ensuite
//! ramenée à -1 dBFS, et le seuil tombe donc toujours à -61 dBFS du
//! fichier rangé, quel que soit le niveau de l'enregistrement. Un son dont
//! la crête n'atteint pas -90 dBFS est tenu pour silencieux, et refusé.
//!
//! **Des marges pour l'attaque et la queue** : 5 ms gardées avant la
//! première trame audible, 20 ms après la dernière, fondues en
//! demi-cosinus. Le fondu ne touche que ces marges, sous le seuil : ni
//! l'attaque ni la queue audible ne changent, et la coupe ne claque pas.
//!
//! Rien d'autre n'est retouché : pas de passe-haut, pas de réverbération,
//! l'enregistrement garde sa couleur.

use super::dsp::samples;
use super::finish::{PEAK, quantized};

/// Le seuil du silence, relatif à la crête : -60 dB.
pub(super) const SILENCE: f64 = 1e-3;

/// La crête sous laquelle un son est silencieux : -90 dBFS.
const SILENT: f64 = 3.162_277_660_168_379_5e-5;

/// Un son mis au propre : ses trames en 16 bits, canaux entrelacés.
#[derive(Debug, Clone, PartialEq)]
pub(super) struct Cleaned {
    pub(super) pcm: Vec<i16>,
    /// Le nombre de trames gardées, à 48 kHz.
    pub(super) frames: usize,
    /// La crête de l'enregistrement, avant le gain, en amplitude.
    pub(super) peak: f64,
}

/// `decoded`, des flottants à `channels` canaux entrelacés, sans ses
/// silences de bord et à sa crête ; `None` s'il est silencieux.
pub(super) fn cleaned(decoded: &[f32], channels: usize) -> Option<Cleaned> {
    let channels = channels.max(1);
    let frames: Vec<&[f32]> = decoded.chunks_exact(channels).collect();
    let peak = decoded
        .iter()
        .fold(0.0_f64, |peak, x| peak.max(f64::from(x.abs())));
    if peak <= SILENT {
        return None;
    }
    let floor = peak * SILENCE;
    let audible = |frame: &&[f32]| frame.iter().any(|x| f64::from(x.abs()) > floor);
    let first = frames.iter().position(audible)?;
    let last = frames.iter().rposition(audible)?;
    let start = first.saturating_sub(samples(0.005));
    let end = (last + 1 + samples(0.02)).min(frames.len());
    let gain = PEAK / peak;
    let mut pcm = Vec::with_capacity((end - start) * channels);
    for (at, frame) in frames.iter().enumerate().take(end).skip(start) {
        let fade = if at < first {
            rise(at - start, first - start)
        } else if at > last {
            rise(end - 1 - at, end - 1 - last)
        } else {
            1.0
        };
        pcm.extend(frame.iter().map(|x| quantized(f64::from(*x) * gain * fade)));
    }
    Some(Cleaned {
        pcm,
        frames: end - start,
        peak,
    })
}

/// La crête `peak`, une amplitude, en dBFS.
pub(super) fn decibels(peak: f64) -> f64 {
    20.0 * peak.log10()
}

/// Le gain du demi-cosinus à la trame `index` d'une montée de `length`.
#[expect(
    clippy::cast_precision_loss,
    reason = "une marge de quelques centaines de trames"
)]
fn rise(index: usize, length: usize) -> f64 {
    let x = index as f64 / length.max(1) as f64;
    0.5 - 0.5 * (std::f64::consts::PI * x).cos()
}

#[cfg(test)]
mod tests {
    use super::{PEAK, cleaned, decibels};

    /// `seconds` de silence, `tone` secondes d'un la à `level`, puis
    /// `seconds` de silence, en mono à 48 kHz.
    #[expect(clippy::cast_precision_loss, reason = "quelques secondes")]
    fn padded(seconds: usize, tone: usize, level: f32) -> Vec<f32> {
        let quiet = vec![0.0; seconds * 48_000];
        let sung = (0..tone * 48_000)
            .map(|index| level * (index as f32 * 440.0 * std::f32::consts::TAU / 48_000.0).sin());
        quiet
            .iter()
            .copied()
            .chain(sung)
            .chain(quiet.clone())
            .collect()
    }

    #[test]
    fn the_silence_around_a_sound_is_cut_to_its_margins() {
        let kept = cleaned(&padded(1, 1, 0.5), 1).map(|kept| kept.frames);
        // Une seconde de son, 5 ms avant, 20 ms après, à une trame près.
        assert!(
            kept.is_some_and(|frames| (49_100..=49_300).contains(&frames)),
            "{kept:?}"
        );
    }

    #[test]
    fn the_peak_is_brought_to_minus_one_dbfs_and_the_original_is_kept() {
        let kept = cleaned(&padded(0, 1, 0.25), 1);
        let peak = kept
            .as_ref()
            .and_then(|kept| kept.pcm.iter().map(|x| x.unsigned_abs()).max());
        let expected = (PEAK * 32_767.0).round();
        assert!(
            peak.is_some_and(|peak| (f64::from(peak) - expected).abs() <= 2.0),
            "{peak:?}"
        );
        let original = kept.map(|kept| decibels(kept.peak));
        assert!(
            original.is_some_and(|db| (db + 12.04).abs() < 0.05),
            "{original:?}"
        );
    }

    #[test]
    fn a_silent_sound_is_none() {
        assert_eq!(cleaned(&vec![0.0; 48_000], 2), None);
    }

    /// Stéréo : une trame est audible par l'un de ses deux canaux, et la
    /// coupe garde les deux canaux ensemble.
    #[test]
    fn a_stereo_sound_keeps_both_channels_frame_by_frame() {
        let mut stereo = vec![0.0; 2 * 48_000];
        stereo[2 * 24_000 + 1] = 0.5;
        let kept = cleaned(&stereo, 2);
        assert!(
            kept.is_some_and(|kept| kept.pcm.len() == 2 * kept.frames),
            "trames entières"
        );
    }
}
