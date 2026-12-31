//! Ce qu'on entend d'un rendu : son canal gauche, relu par ffmpeg en PCM,
//! puis mesuré fenêtre par fenêtre.
//!
//! Aucune valeur d'échantillon n'est attendue : le son passe par
//! l'encodeur AAC du préréglage, avec pertes. Ce qui se mesure dans chaque
//! fenêtre est l'amplitude du sinus de 440 Hz, par une DFT d'un seul point
//! — la mesure de `crates/render/tests/audio.rs` —, celle de trois témoins
//! qu'aucune piste ne joue, et la crête.
//!
//! **Une fenêtre fait 50 ms** : 2 400 échantillons à 48 kHz, où 440 Hz
//! tient 22 périodes entières, et les témoins 220, 660 et 1 320 Hz 11, 33
//! et 66. Toutes ces fréquences sont orthogonales sur la fenêtre : aucune
//! ne fuit sur l'autre, et un témoin ne monte que si autre chose qu'un
//! sinus pur sonne.

use std::error::Error as StdError;
use std::f64::consts::TAU;
use std::path::Path;
use std::process::{Command, Stdio};

/// Échantillons par fenêtre : 50 ms à [`RATE`].
const WINDOW: usize = 2_400;

/// Durée d'une fenêtre, en millisecondes.
pub(super) const WINDOW_MS: u32 = 50;

/// La fréquence à laquelle ffmpeg rend le son relu : celle du rendu.
const RATE: f64 = 48_000.0;

/// Le sinus que le moteur de l'épreuve dit.
const TONE: f64 = 440.0;

/// Les témoins : l'octave en dessous, la quinte au-dessus, l'octave
/// au-dessus de celle-ci. Aucune piste ne les joue.
const WITNESSES: [f64; 3] = [220.0, 660.0, 1_320.0];

/// Ce qu'une fenêtre du rendu porte, en fractions de la pleine échelle.
#[derive(Debug)]
pub(super) struct Window {
    /// Début de la fenêtre dans le rendu, en millisecondes.
    pub(super) start_ms: u32,
    /// Amplitude du sinus de 440 Hz.
    pub(super) tone: f64,
    /// Amplitude du plus fort des témoins.
    pub(super) witness: f64,
    /// Plus grande valeur absolue d'un échantillon.
    pub(super) peak: f64,
}

/// Les fenêtres entières du son de `video`, dans l'ordre.
///
/// # Errors
///
/// ffmpeg qui refuse le fichier, ou un rendu sans son.
pub(super) fn heard(ffmpeg: &Path, video: &Path) -> Result<Vec<Window>, Box<dyn StdError>> {
    let left = left_channel(ffmpeg, video)?;
    let (windows, _rest) = left.as_chunks::<WINDOW>();
    windows
        .iter()
        .zip((0..).step_by(usize::try_from(WINDOW_MS)?))
        .map(|(samples, start_ms)| measured(samples, start_ms))
        .collect()
}

/// Le canal gauche du premier flux audio de `video`, décodé en PCM 16 bits
/// stéréo à 48 kHz et ramené dans `[-1, 1]`.
fn left_channel(ffmpeg: &Path, video: &Path) -> Result<Vec<f64>, Box<dyn StdError>> {
    let mut command = Command::new(ffmpeg);
    command.args(["-hide_banner", "-nostdin", "-v", "error"]);
    command.arg("-i").arg(video);
    command.args(["-map", "0:a:0", "-ac", "2", "-ar", "48000"]);
    command.args(["-c:a", "pcm_s16le", "-f", "s16le", "-"]);
    let output = command.stdin(Stdio::null()).output()?;
    if !output.status.success() {
        let stderr = String::from_utf8_lossy(&output.stderr);
        return Err(format!("relecture du son : ffmpeg {} :\n{stderr}", output.status).into());
    }
    // Quatre octets par trame : le canal gauche, puis le droit.
    let (frames, _rest) = output.stdout.as_chunks::<4>();
    Ok(frames
        .iter()
        .map(|[low, high, ..]| f64::from(i16::from_le_bytes([*low, *high])) / 32_768.0)
        .collect())
}

/// La fenêtre `samples`, qui commence à `start_ms`.
fn measured(samples: &[f64], start_ms: u32) -> Result<Window, Box<dyn StdError>> {
    let witness = WITNESSES
        .into_iter()
        .map(|frequency| amplitude(samples, frequency))
        .collect::<Result<Vec<_>, _>>()?
        .into_iter()
        .fold(0.0, f64::max);
    Ok(Window {
        start_ms,
        tone: amplitude(samples, TONE)?,
        witness,
        peak: samples
            .iter()
            .map(|sample| sample.abs())
            .fold(0.0, f64::max),
    })
}

/// L'amplitude de `frequency` dans `samples` : une DFT d'un seul point,
/// normalisée pour qu'un sinus d'amplitude `a` qui tient un nombre entier
/// de périodes dans la fenêtre rende `a`.
fn amplitude(samples: &[f64], frequency: f64) -> Result<f64, Box<dyn StdError>> {
    let step = TAU * frequency / RATE;
    let (mut real, mut imaginary, mut angle) = (0.0, 0.0, 0.0_f64);
    for sample in samples {
        real += sample * angle.cos();
        imaginary -= sample * angle.sin();
        angle += step;
    }
    let count = f64::from(u32::try_from(samples.len())?);
    Ok(2.0 * f64::hypot(real, imaginary) / count)
}
