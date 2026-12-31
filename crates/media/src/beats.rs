//! Le rythme d'une musique (SV-432) : son tempo, ses temps, ses temps
//! forts et ses drops, pour caler coupes, coups de zoom et pulsations sans
//! l'écouter.
//!
//! Les échantillons viennent du même processus `ffmpeg` que la forme
//! d'onde (`waveform.rs` : premier flux audio, mono, 48 kHz), ramenés à
//! 24 kHz par moyenne de paires ; l'analyse est du Rust pur sur ces
//! nombres (`onset.rs`, `tempo.rs`, `meter.rs`), sans dépendance : une FFT
//! de 1 024 points (`fft.rs`) et quelques sommes suffisent à une musique
//! de montage, régulière et à quatre temps. C'est l'algorithme du script
//! que l'utilisateur employait, repris ici pour que le montage passe par
//! Svarog seul.
//!
//! **Les instants sont des rationnels** à l'échantillon de 24 kHz près,
//! réduits : un temps qui tombe sur une trame à 24 ou 25 i/s s'écrit dans
//! sa base (`1/2`, `3/4`), un autre dans celle des échantillons. Le flux
//! d'une fenêtre culmine quand l'attaque entre dans sa moitié avant :
//! l'instant d'un pas est donc son début plus [`LATENCY`], mesuré sur un
//! clic (`tests/beats.rs`).
//!
//! Le résultat se garde dans le cache sous
//! [`crate::CacheCategory::Beats`], dans la forme de `store.rs` :
//! `cache.get_or_create(key, |path| tracker.write_beats(entry, path))`.

use std::path::{Path, PathBuf};
use std::time::Duration;

use serde::{Deserialize, Serialize};
use svarog_timeline::Timecode;

use crate::domain::Error;
use crate::ffmpeg_audio::AudioSource;
use crate::index::MediaEntry;
use crate::journal;
use crate::port::BeatWriter;
use crate::waveform::FfmpegWaveformExtractor;

pub use self::store::{read_beats, write_beats};

use self::onset::{HOP, RATE};

mod fft;
mod meter;
mod onset;
mod store;
mod tempo;
#[cfg(test)]
mod tests;

/// Ce qui sépare le début d'un pas de l'attaque qui le fait culminer, en
/// échantillons à 24 kHz.
const LATENCY: usize = 784;

/// Le rythme d'un média, en temps du média.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Beats {
    /// La durée moyenne d'un temps ; `None` quand aucun tempo ne se lit
    /// (silence, son trop court) — les listes sont alors vides.
    pub period: Option<Timecode>,
    /// Chaque temps, dans l'ordre.
    pub beats: Vec<Timecode>,
    /// Les temps forts, débuts de mesure : une part de `beats`.
    pub bars: Vec<Timecode>,
    /// Les montées brutales d'énergie, chacune sur un temps fort.
    pub surges: Vec<Surge>,
}

/// Une montée brutale d'énergie — un drop.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Surge {
    /// Le temps fort où elle tombe.
    pub at: Timecode,
    /// Sa force, en millièmes de l'énergie maximale du média.
    pub strength: u16,
}

/// Le rythme des échantillons `samples`, mono à 24 kHz.
fn analyze(samples: &[f32]) -> Beats {
    let envelope = onset::envelope(samples);
    let Some(period) = tempo::period(&envelope.onset) else {
        return Beats {
            period: None,
            beats: Vec::new(),
            bars: Vec::new(),
            surges: Vec::new(),
        };
    };
    let steps = tempo::track(&envelope.onset, period);
    let bars = meter::bars(&envelope.onset, &steps);
    let surges = meter::drops(&envelope.rms, &bars)
        .into_iter()
        .map(|jump| Surge {
            at: instant(jump.at),
            strength: jump.strength,
        })
        .collect();
    Beats {
        period: tempo::slope(&steps).map(span),
        beats: steps.into_iter().map(instant).collect(),
        bars: bars.into_iter().map(instant).collect(),
        surges,
    }
}

/// L'instant de l'attaque du pas `step`.
fn instant(step: usize) -> Timecode {
    let samples = i64::try_from(step * HOP + LATENCY).unwrap_or(i64::MAX);
    at_rate(samples)
}

/// `steps` pas, arrondis à l'échantillon.
#[expect(
    clippy::cast_possible_truncation,
    reason = "une période de quelques dizaines de pas, en échantillons"
)]
fn span(steps: f64) -> Timecode {
    #[expect(clippy::cast_precision_loss, reason = "HOP vaut 240")]
    let samples = (steps * HOP as f64).round() as i64;
    at_rate(samples)
}

/// `samples` échantillons à 24 kHz, réduits.
fn at_rate(samples: i64) -> Timecode {
    match Timecode::new(samples, RATE) {
        Ok(at) => at,
        // `new` ne refuse qu'un dénominateur nul, et `RATE` vaut 24 000.
        Err(_) => unreachable!("RATE n'est pas nul"),
    }
}

/// Le rythme d'un média par `ffmpeg`, un processus par analyse.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct FfmpegBeatTracker {
    decoder: FfmpegWaveformExtractor,
}

impl FfmpegBeatTracker {
    /// `binary` : `ffmpeg`, tel que [`crate::FfmpegBinaries::ffmpeg`] le
    /// rend ; `timeout` : au-delà, le processus est tué et l'analyse rend
    /// [`Error::Timeout`].
    #[must_use]
    pub fn new(binary: PathBuf, timeout: Duration) -> Self {
        Self {
            decoder: FfmpegWaveformExtractor::new(binary, timeout),
        }
    }

    /// Le rythme du premier flux audio de `source`, sur tout le média.
    ///
    /// Bloque le fil appelant le temps du processus et de l'analyse.
    ///
    /// # Errors
    ///
    /// Celles du décodage de la forme d'onde
    /// ([`FfmpegWaveformExtractor::waveform`]) : [`Error::Unsupported`]
    /// sans flux audio, [`Error::NotFound`], [`Error::Timeout`],
    /// [`Error::Unreadable`].
    pub fn beats(&self, source: AudioSource<'_>) -> Result<Beats, Error> {
        let operation = journal::operation!("beats", source.path);
        journal::timed(&operation, || {
            let samples = self.decoder.decode(source, None)?;
            Ok(analyze(&halved(&samples)))
        })
    }
}

impl BeatWriter for FfmpegBeatTracker {
    fn write_beats(&self, entry: &MediaEntry, output: &Path) -> Result<(), Error> {
        write_beats(output, &self.beats(AudioSource::from(entry))?)
    }
}

/// `samples` à 48 kHz ramenés à 24 kHz par moyenne de paires : un
/// passe-bas grossier, assez pour des attaques.
fn halved(samples: &[f32]) -> Vec<f32> {
    let (pairs, _odd_tail) = samples.as_chunks::<2>();
    pairs.iter().map(|[a, b]| f32::midpoint(*a, *b)).collect()
}
