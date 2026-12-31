//! L'enveloppe d'attaque d'un son : à chaque pas de [`HOP`] échantillons,
//! ce que le spectre a gagné depuis le pas précédent (le flux spectral),
//! et l'énergie du pas.
//!
//! Le flux se lit sur le logarithme des modules (`ln(1 + 30·|X|)`) : une
//! caisse claire discrète gagne autant qu'une grosse caisse forte, et c'est
//! le moment de l'attaque qui compte, pas sa force. Seuls les gains
//! comptent — une raie qui s'éteint n'est pas une attaque. La tendance
//! lente (moyenne glissante de [`TREND`] pas) est retirée : un crescendo
//! n'est pas un temps.

use super::fft::magnitudes;

/// La fréquence à laquelle l'analyse lit le son.
pub(super) const RATE: u32 = 24_000;
/// La fenêtre du spectre, en échantillons : 43 ms.
pub(super) const WINDOW: usize = 1_024;
/// Le pas entre deux fenêtres : 10 ms, cent valeurs d'enveloppe par
/// seconde.
pub(super) const HOP: usize = 240;
/// Les pas de la moyenne glissante retirée.
const TREND: usize = 16;

/// L'enveloppe d'un son, un élément par pas.
#[derive(Debug, Default)]
pub(super) struct Envelope {
    /// Le flux spectral, sa tendance lente retirée, jamais négatif.
    pub(super) onset: Vec<f32>,
    /// La valeur efficace de chaque fenêtre.
    pub(super) rms: Vec<f32>,
}

/// L'enveloppe de `samples`, mono à [`RATE`] ; vide pour un son plus court
/// qu'une fenêtre.
pub(super) fn envelope(samples: &[f32]) -> Envelope {
    let Some(frames) = samples.len().checked_sub(WINDOW).map(|rest| rest / HOP + 1) else {
        return Envelope::default();
    };
    let window = hann();
    let mut flux = Vec::with_capacity(frames);
    let mut rms = Vec::with_capacity(frames);
    let mut previous: Option<Vec<f32>> = None;
    for frame in 0..frames {
        let slice = &samples[frame * HOP..frame * HOP + WINDOW];
        let windowed: Vec<f32> = slice.iter().zip(&window).map(|(s, w)| s * w).collect();
        rms.push(efficient(&windowed));
        let spectrum: Vec<f32> = magnitudes(&windowed)
            .into_iter()
            .map(|m| (30.0 * m).ln_1p())
            .collect();
        let gain = previous.as_ref().map_or(0.0, |before| {
            spectrum
                .iter()
                .zip(before)
                .map(|(now, then)| (now - then).max(0.0))
                .sum()
        });
        flux.push(gain);
        previous = Some(spectrum);
    }
    Envelope {
        onset: detrended(&flux),
        rms,
    }
}

/// La fenêtre de Hann de [`WINDOW`] points.
#[expect(clippy::cast_precision_loss, reason = "des rangs de 1 024 points")]
fn hann() -> Vec<f32> {
    let n = WINDOW as f32;
    (0..WINDOW)
        .map(|i| 0.5 - 0.5 * (2.0 * std::f32::consts::PI * i as f32 / n).cos())
        .collect()
}

/// La valeur efficace de `values`.
#[expect(clippy::cast_precision_loss, reason = "une fenêtre de 1 024 points")]
fn efficient(values: &[f32]) -> f32 {
    let energy: f32 = values.iter().map(|v| v * v).sum();
    (energy / values.len().max(1) as f32).sqrt()
}

/// `flux` moins sa moyenne glissante de [`TREND`] pas centrée, ramené à
/// zéro en dessous.
#[expect(clippy::cast_precision_loss, reason = "seize pas")]
fn detrended(flux: &[f32]) -> Vec<f32> {
    let half = TREND / 2;
    (0..flux.len())
        .map(|i| {
            let from = i.saturating_sub(half);
            let to = (i + half).min(flux.len());
            let trend: f32 = flux[from..to].iter().sum::<f32>() / TREND as f32;
            (flux[i] - trend).max(0.0)
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_sound_shorter_than_a_window_has_no_envelope() {
        let envelope = envelope(&vec![0.5; WINDOW - 1]);
        assert!(envelope.onset.is_empty() && envelope.rms.is_empty());
    }

    #[test]
    fn a_click_rises_the_envelope_only_where_it_enters() {
        let mut samples = vec![0.0; RATE as usize];
        samples[12_000] = 1.0;
        let onset = envelope(&samples).onset;
        let loudest = onset
            .iter()
            .enumerate()
            .max_by(|a, b| a.1.total_cmp(b.1))
            .map(|(frame, _)| frame)
            .unwrap_or_default();
        // La fenêtre qui voit entrer le clic commence au plus une fenêtre
        // avant lui.
        let start = loudest * HOP;
        assert!((12_000 - WINDOW..=12_000).contains(&start), "{start}");
        assert!(onset[..10].iter().all(|v| *v == 0.0));
    }

    #[test]
    fn a_steady_tone_gives_no_onset_after_its_start() {
        let samples: Vec<f32> = (0..RATE)
            .map(|i| {
                let phase = f32::from(u16::try_from(i % 240).unwrap_or(0)) / 240.0;
                (2.0 * std::f32::consts::PI * phase).sin()
            })
            .collect();
        let onset = envelope(&samples).onset;
        assert!(onset[10..].iter().all(|v| *v < 1.0), "{onset:?}");
    }
}
