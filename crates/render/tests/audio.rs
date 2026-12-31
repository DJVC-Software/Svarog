//! Le son du graphe rendu par un vrai ffmpeg (docs/INGENIERIE.md § 3.5),
//! et mesuré : deux médias `lavfi` écrits dans un dossier temporaire —
//! une vidéo dont le son est un sinus à 440 Hz, un WAV d'un sinus à
//! 880 Hz —, une timeline de deux secondes qui pose l'un sur sa piste
//! vidéo et l'autre sur une piste audio, compilée, rendue, et le WAV de
//! sortie analysé : les deux fréquences y sont, chacune bien au-dessus
//! d'un témoin qu'aucune piste ne joue.
//!
//! L'analyse est une DFT d'un point par fréquence, écrite ici : quelques
//! milliers d'échantillons suffisent et aucune dépendance ne s'ajoute au
//! workspace pour cela. La fenêtre fait 4 800 échantillons, un dixième de
//! seconde à 48 kHz : toute fréquence multiple de 10 Hz y tient un nombre
//! entier de périodes, si bien que 440, 880 et les témoins sont
//! orthogonaux et qu'aucun ne fuit sur l'autre.
//!
//! Le ffmpeg est celui que `media` trouve et vérifie
//! ([`FfmpegBinaries::discover`]) ; sans ffmpeg utilisable sur ce poste,
//! le test le dit sur stderr et rend `Ok(())`, comme `tests/compile.rs`.
//! Le dossier de travail et le lancement d'un processus viennent de
//! `common` ; le rendu, non : `common::render` écrit un MP4 des deux
//! sorties, quand la mesure demande le son seul, en PCM, sans codec
//! entre le graphe et la DFT.

// Un rendu non joué se dit au lecteur du journal de test ; le test
// n'installe aucun abonné `tracing`, stderr est ce qu'il a.
#![allow(clippy::print_stderr)]

use std::error::Error as StdError;
use std::f64::consts::TAU;
use std::fs;
use std::num::NonZeroU32;
use std::path::{Path, PathBuf};
use std::process::Command;
use std::time::Duration;

use svarog_media::{FfmpegBinaries, FfprobeProber, MediaIndex};
use svarog_render::{FilterGraph, FontIndex, Input, compile};
use svarog_timeline::{
    Clip, FrameRate, IdGen, MediaId, TimeRange, Timecode, Timeline, TimelineSettings, TrackKind,
};

mod common;

use common::{run, temp_dir};

type TestResult = Result<(), Box<dyn StdError>>;

/// Résolution de la timeline : 16:9, quand le média l'est en 4:3.
const RESOLUTION: (u32, u32) = (640, 360);

/// Un dixième de seconde à 48 kHz : toute fréquence multiple de 10 Hz y
/// tient un nombre entier de périodes.
const WINDOW: usize = 4_800;

/// `n / den` secondes.
fn at(num: i64, den: u32) -> Result<Timecode, Box<dyn StdError>> {
    Ok(Timecode::new(num, den)?)
}

/// Écrit en `path` 3 s de `testsrc` 320 × 240 à 25 i/s dont le son est un
/// sinus à `frequency` Hz, comme `scripts/fixtures.sh`.
fn picture(binaries: &FfmpegBinaries, path: &Path, frequency: u32) -> TestResult {
    let mut command = Command::new(binaries.ffmpeg());
    command.args(["-hide_banner", "-nostdin", "-v", "error", "-y"]);
    command.args(["-f", "lavfi", "-i", "testsrc=size=320x240:rate=25"]);
    command.args(["-f", "lavfi", "-i"]);
    command.arg(format!("sine=frequency={frequency}:sample_rate=48000"));
    command.args(["-t", "3", "-c:v", "libx264", "-preset", "ultrafast"]);
    command.args(["-pix_fmt", "yuv420p", "-c:a", "aac"]);
    command.arg(path);
    run(command, "média d'image")
}

/// Écrit en `path` 3 s d'un sinus à `frequency` Hz, mono, sans image.
fn voice(binaries: &FfmpegBinaries, path: &Path, frequency: u32) -> TestResult {
    let mut command = Command::new(binaries.ffmpeg());
    command.args(["-hide_banner", "-nostdin", "-v", "error", "-y"]);
    command.args(["-f", "lavfi", "-i"]);
    command.arg(format!("sine=frequency={frequency}:sample_rate=48000"));
    command.args(["-t", "3", "-ac", "1", "-c:a", "pcm_s16le"]);
    command.arg(path);
    run(command, "média de voix")
}

/// Deux secondes de `picture` sur la piste vidéo et de `voice` sur une
/// piste audio, toutes deux depuis le début de leur source.
fn timeline(
    index: &MediaIndex,
    picture: MediaId,
    voice: MediaId,
) -> Result<Timeline, Box<dyn StdError>> {
    let time_base = NonZeroU32::new(48_000).ok_or("base nulle")?;
    let settings = TimelineSettings::new(time_base, FrameRate::FPS_25, RESOLUTION)?;
    let mut timeline = Timeline::new(settings);
    let source = TimeRange::new(at(0, 1)?, at(2, 1)?)?;
    for (kind, name, media) in [
        (TrackKind::Video, "V1", picture),
        (TrackKind::Audio, "A1", voice),
    ] {
        let track = timeline.add_track(kind, name)?;
        let media = index.media_ref(media).ok_or("média absent de l'index")?;
        let clip = Clip::new(timeline.fresh()?, &media, source, at(0, 1)?)?;
        timeline.add_clip(track, clip)?;
    }
    timeline.check_invariants()?;
    Ok(timeline)
}

/// Rend le son de `graph` dans `dir` et rend le chemin du WAV : l'image
/// passe par `-f null`, seul le son est écrit, en PCM 16 bits pour être
/// mesuré tel que le graphe le rend. Le graphe est écrit dans un fichier
/// que lit `-/filter_complex`, comme `common::render` le fait et dit
/// pourquoi.
fn render_sound(
    binaries: &FfmpegBinaries,
    graph: &FilterGraph,
    dir: &Path,
) -> Result<PathBuf, Box<dyn StdError>> {
    let script = dir.join("filters.txt");
    fs::write(&script, graph.to_string())?;
    let output = dir.join("mix.wav");
    let mut command = Command::new(binaries.ffmpeg());
    command.args(["-hide_banner", "-nostdin", "-v", "error", "-y"]);
    for input in &graph.inputs {
        match input {
            Input::File(path) => command.arg("-i").arg(path),
            Input::Still(path) => command.args(["-loop", "1", "-i"]).arg(path),
            Input::Sequence { pattern, sequence } => {
                let rate = format!("{}/{}", sequence.rate.num(), sequence.rate.den());
                command.args(["-framerate", &rate, "-start_number"]);
                command
                    .arg(sequence.first.to_string())
                    .arg("-i")
                    .arg(pattern)
            }
            Input::Lavfi(description) => command.args(["-f", "lavfi", "-i", description]),
        };
    }
    command.arg("-/filter_complex").arg(&script);
    command.args(["-map", &graph.outputs.0.to_string(), "-f", "null", "-"]);
    command.args(["-map", &graph.outputs.1.to_string(), "-c:a", "pcm_s16le"]);
    command.arg(&output);
    run(command, "rendu")?;
    Ok(output)
}

/// Un WAV PCM 16 bits relu : sa forme, et son canal gauche ramené dans
/// `[-1, 1]`.
struct Wav {
    channels: u16,
    rate: u32,
    bits: u16,
    left: Vec<f64>,
}

/// L'entier de quatre octets écrit en `at`, petit-boutiste.
fn u32_at(raw: &[u8], at: usize) -> Result<u32, Box<dyn StdError>> {
    let bytes = raw.get(at..at + 4).ok_or("entier tronqué")?;
    Ok(u32::from_le_bytes(bytes.try_into()?))
}

/// L'entier de deux octets écrit en `at`, petit-boutiste.
fn u16_at(raw: &[u8], at: usize) -> Result<u16, Box<dyn StdError>> {
    let bytes = raw.get(at..at + 2).ok_or("entier tronqué")?;
    Ok(u16::from_le_bytes(bytes.try_into()?))
}

/// Lit `path` : les morceaux du RIFF sont parcourus jusqu'à `fmt ` et
/// `data`, que rien n'oblige à se suivre — ffmpeg en écrit d'autres
/// entre les deux.
fn read_wav(path: &Path) -> Result<Wav, Box<dyn StdError>> {
    let raw = fs::read(path)?;
    if raw.get(..4) != Some(b"RIFF") || raw.get(8..12) != Some(b"WAVE") {
        return Err("pas un fichier WAV".into());
    }
    let (mut format, mut data) = (None, None);
    let mut at = 12;
    while at + 8 <= raw.len() {
        let size = usize::try_from(u32_at(&raw, at + 4)?)?;
        let body = raw.get(at + 8..at + 8 + size).ok_or("morceau tronqué")?;
        match raw.get(at..at + 4) {
            Some(b"fmt ") => format = Some(body),
            Some(b"data") => data = Some(body),
            _ => {}
        }
        // Un morceau de taille impaire est suivi d'un octet de calage.
        at += 8 + size + size % 2;
    }
    let format = format.ok_or("aucun morceau fmt")?;
    let data = data.ok_or("aucun morceau data")?;
    let (channels, rate, bits) = (u16_at(format, 2)?, u32_at(format, 4)?, u16_at(format, 14)?);
    if bits != 16 {
        return Err(format!("{bits} bits par échantillon, 16 attendus").into());
    }
    let stride = usize::from(channels) * 2;
    let left = data
        .chunks_exact(stride)
        .map(|frame| {
            let sample = frame.get(..2).ok_or("échantillon tronqué")?;
            Ok(f64::from(i16::from_le_bytes(sample.try_into()?)) / 32_768.0)
        })
        .collect::<Result<Vec<f64>, Box<dyn StdError>>>()?;
    Ok(Wav {
        channels,
        rate,
        bits,
        left,
    })
}

/// L'amplitude de `frequency` dans `samples`, échantillonnés à `rate` :
/// une DFT d'un seul point. Les amplitudes ne se comparent qu'entre
/// elles, sur la même fenêtre ; rien ne les normalise.
fn magnitude(samples: &[f64], frequency: f64, rate: f64) -> f64 {
    let step = TAU * frequency / rate;
    let (mut real, mut imaginary, mut angle) = (0.0, 0.0, 0.0);
    for sample in samples {
        real += sample * f64::cos(angle);
        imaginary -= sample * f64::sin(angle);
        angle += step;
    }
    f64::hypot(real, imaginary)
}

#[test]
fn two_tracks_of_sine_are_mixed_and_both_peaks_are_measured() -> TestResult {
    let Some(binaries) = common::ffmpeg("audio")? else {
        return Ok(());
    };
    let dir = temp_dir("audio")?;
    let (image, sound) = (dir.join("picture.mp4"), dir.join("voice.wav"));
    picture(&binaries, &image, 440)?;
    voice(&binaries, &sound, 880)?;
    let prober = FfprobeProber::new(binaries.ffprobe().to_path_buf(), Duration::from_secs(30));
    let mut index = MediaIndex::default();
    let mut ids = IdGen::new();
    let image = index.import(&prober, &mut ids, &image)?;
    let sound = index.import(&prober, &mut ids, &sound)?;
    let timeline = timeline(&index, image, sound)?;

    let fonts = FontIndex::default();
    let graph = compile(&timeline, common::assets(&index, &fonts), None, None)?;
    graph.validate()?;
    let wav = read_wav(&render_sound(&binaries, &graph, &dir)?)?;
    assert_eq!(
        (wav.channels, wav.rate, wav.bits),
        (2, 48_000, 16),
        "la sortie audio a la forme que le graphe donne"
    );
    assert_eq!(wav.left.len(), 96_000, "deux secondes à 48 kHz");

    // Au milieu du rendu, loin de l'amorce de l'encodeur AAC de la
    // source.
    let middle = &wav.left[(wav.left.len() - WINDOW) / 2..][..WINDOW];
    let rate = f64::from(wav.rate);
    let witness = [220.0, 660.0, 1_320.0]
        .into_iter()
        .map(|frequency| magnitude(middle, frequency, rate))
        .fold(0.0, f64::max);
    for tone in [440.0, 880.0] {
        let peak = magnitude(middle, tone, rate);
        assert!(
            peak > witness * 100.0,
            "{tone} Hz : {peak}, témoin le plus fort : {witness}"
        );
    }
    // Le dossier ne s'efface qu'après un rendu vérifié : un échec le laisse
    // à inspecter, et un dossier temporaire qui reste n'invalide rien.
    let _ = fs::remove_dir_all(&dir);
    Ok(())
}
