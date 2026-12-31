//! LE CRITÈRE du gain en lecture (SV-475) : sous un master de −14 LUFS,
//! le mix que la fenêtre fait entendre mesure −14 LUFS, mesuré par le
//! même `ebur128` que l'export, à 0,3 LU près.

use std::error::Error;
use std::fs;
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::time::Duration;

use svarog_media::FfmpegLoudnessMeter;

use super::fixture::{ffmpeg, one_clip};
use super::loudness;
use super::mix::{Buffers, Mix};
use super::pcm::Pcm;
use crate::domain::{Source, voices};

type TestResult = Result<(), Box<dyn Error>>;

/// Les secondes de l'épreuve.
const SECONDS: i64 = 4;

/// La sonie mesurée par `ebur128` de `pcm`, du 16 bits stéréo à 48 kHz,
/// écrit en WAV sous `dir`.
fn measured(pcm: &[u8], dir: &Path) -> Result<i32, Box<dyn Error>> {
    let raw = dir.join("entendu.pcm");
    fs::write(&raw, pcm)?;
    let wav = dir.join("entendu.wav");
    let (raw, out) = (raw.to_string_lossy(), wav.to_string_lossy());
    let read = ["-f", "s16le", "-ar", "48000", "-ac", "2", "-i", &raw, &out];
    ffmpeg(&read)?;
    let meter = FfmpegLoudnessMeter::new(PathBuf::from("ffmpeg"), Duration::from_secs(30));
    Ok(meter.measure_mix(&wav)?.integrated)
}

/// Le mix entier de `mix`, en 16 bits.
fn heard(mix: &Mix, frames: usize) -> Vec<u8> {
    let mut buffers = Buffers::new(480);
    let mut out = Vec::with_capacity(frames * 4);
    let mut first = 0;
    while out.len() < frames * 4 {
        let count = 480.min(frames - out.len() / 4);
        let bytes = mix.block(i64::try_from(first).unwrap_or(0), count, &mut buffers);
        out.extend_from_slice(&buffers.out[..bytes]);
        first += count;
    }
    out
}

#[test]
// Les sonies avant et après se disent au journal de test : la PR les
// rapporte.
#[allow(clippy::print_stderr)]
fn a_quiet_mix_is_heard_at_the_master_target() -> TestResult {
    let dir = std::env::temp_dir().join(format!("svarog-mastered-{}", std::process::id()));
    fs::create_dir_all(&dir)?;
    let file = dir.join("faible.wav").to_string_lossy().into_owned();
    let tone = format!("aevalsrc=0.05*sin(2*PI*440*t)*(0.7+0.3*sin(2*PI*2*t)):s=48000:d={SECONDS}");
    let made = [
        "-f",
        "lavfi",
        "-i",
        &tone,
        "-ac",
        "2",
        "-c:a",
        "pcm_s16le",
        &file,
    ];
    if !ffmpeg(&made)? {
        return Ok(());
    }
    let (scene, media) = one_clip(SECONDS)?;
    let sources = [Source {
        media,
        file: Some(file),
    }];
    let mut mix = Mix::default();
    for voice in voices(&scene, &sources, &[]) {
        let pcm = Arc::new(Pcm::wav(Path::new(&voice.source))?);
        mix.voices.push((voice, pcm));
    }
    let frames = usize::try_from(SECONDS)? * 48_000;
    let before = measured(&heard(&mix, frames), &dir)?;
    mix.gain = loudness::gain(&mix, frames, -140);
    let after = measured(&heard(&mix, frames), &dir)?;
    eprintln!("SV-475 : en lecture, avant {before} après {after} dixièmes de LUFS");
    assert!(before < -200, "l'épreuve n'est pas faible : {before}");
    assert!(
        (after + 140).abs() <= 3,
        "entendu à {after} dixièmes de LUFS"
    );
    fs::remove_dir_all(&dir)?;
    Ok(())
}
