//! Le moteur de l'épreuve du rendu : il dit tout texte par le même son,
//! un sinus à 440 Hz d'une seconde et demie, à mi-échelle — un son qu'on
//! reconnaît dans le fichier rendu, d'une durée qu'on connaît.
//!
//! Le faux des autres épreuves (`testing/speech/fake.rs`) rend une demi-seconde
//! de silence : rien ne s'en entendrait. Celui-ci écrit, par le même
//! en-tête WAV, des échantillons qu'on peut chercher après un encodeur avec
//! pertes, et sous le cache, hors des racines, comme les adaptateurs réels.

use std::error::Error as StdError;
use std::f64::consts::TAU;
use std::num::{NonZeroU8, NonZeroU32};
use std::path::PathBuf;
use std::sync::Arc;
use std::sync::atomic::{AtomicUsize, Ordering};

use svarog_speech::{
    AudioFormat, AudioSpec, Cost, CostUnit, Error, LanguageTag, SynthOutput, SynthRequest,
    Synthesizer, Voice,
};
use svarog_timeline::Timecode;

use crate::testing::{WAV_RATE, write_wav};

/// La fréquence du sinus, en hertz.
const FREQUENCY: f64 = 440.0;

/// Une seconde et demie à `WAV_RATE`.
const SAMPLES: u32 = 72_000;

/// Mi-échelle : assez fort pour dominer tout bruit d'encodage, assez loin
/// de la pleine échelle pour qu'aucun échantillon ne sature.
const AMPLITUDE: f64 = 16_384.0;

/// Un moteur qui dit tout texte par le sinus, et compte ses synthèses.
pub(super) struct Tone {
    dir: PathBuf,
    spec: AudioSpec,
    duration: Timecode,
    said: AtomicUsize,
}

impl Tone {
    /// Un moteur qui rend sous `dir`, créé au premier rendu.
    ///
    /// # Errors
    ///
    /// Celle du domaine du temps, ou une fréquence nulle : ni l'une ni
    /// l'autre n'arrivent sur ces constantes.
    pub(super) fn new(dir: PathBuf) -> Result<Arc<Self>, Box<dyn StdError>> {
        Ok(Arc::new(Self {
            dir,
            spec: AudioSpec {
                sample_rate: NonZeroU32::new(WAV_RATE).ok_or("fréquence nulle")?,
                channels: NonZeroU8::MIN,
                format: AudioFormat::Wav,
            },
            duration: Timecode::new(i64::from(SAMPLES), WAV_RATE)?,
            said: AtomicUsize::new(0),
        }))
    }

    /// Combien de synthèses le moteur a rendues.
    pub(super) fn said(&self) -> usize {
        self.said.load(Ordering::SeqCst)
    }
}

impl Synthesizer for Tone {
    /// Aucune voix : l'épreuve n'en liste pas, et le moteur dit tout
    /// identifiant de la même façon.
    fn voices(&self, _lang: &LanguageTag) -> Result<Vec<Voice>, Error> {
        Ok(Vec::new())
    }

    fn synthesize(&self, req: SynthRequest) -> Result<SynthOutput, Error> {
        let rank = self.said.fetch_add(1, Ordering::SeqCst);
        let path = self.dir.join(format!("ton-{rank}.wav"));
        write_wav(&path, &sine()).map_err(|source| Error::OutputUnwritable {
            path: path.clone(),
            detail: source.to_string(),
        })?;
        let characters = req.text().chars().count();
        Ok(SynthOutput {
            path,
            spec: self.spec,
            duration: self.duration,
            cost: Some(Cost {
                units: u64::try_from(characters).unwrap_or(u64::MAX),
                unit: CostUnit::Characters,
            }),
        })
    }
}

/// `SAMPLES` échantillons du sinus, depuis la phase nulle.
fn sine() -> Vec<i16> {
    let step = TAU * FREQUENCY / f64::from(WAV_RATE);
    (0..SAMPLES)
        .map(|n| level(AMPLITUDE * f64::sin(step * f64::from(n))))
        .collect()
}

/// L'échantillon entier le plus proche de `value`.
#[expect(
    clippy::cast_possible_truncation,
    reason = "|value| ≤ AMPLITUDE, sous i16::MAX : rien ne se tronque"
)]
fn level(value: f64) -> i16 {
    value.round() as i16
}
