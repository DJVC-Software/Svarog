//! L'export sans musique et les pistes séparées (SV-484), rendus par un
//! vrai ffmpeg et mesurés sur le son décodé.
//!
//! Quatre secondes d'image sans son ; une voix, sinus de 440 Hz de 1 s à
//! 3 s ; une musique, sinus de 1 000 Hz sur tout le plan, qui entre en
//! fondu et baisse de 12 dB sous la voix. Chaque piste a sa fréquence :
//! ce qu'un rendu garde de l'une se lit à son énergie (Goertzel, sous
//! une fenêtre de Hann).
//!
//! La piste guide (SV-485), absente de tout rendu sauf d'une lecture, se
//! mesure sur le même montage (`mixdown/guide.rs`).

// Un rendu non joué se dit au lecteur du journal de test.
#![allow(clippy::print_stderr)]

use std::error::Error as StdError;
use std::num::NonZeroU32;
use std::path::{Path, PathBuf};
use std::process::Command;
use std::sync::Arc;
use std::time::Duration;

use svarog_media::{FfmpegBinaries, FfmpegLoudnessMeter, FfprobeProber, MediaIndex, ProxyPolicy};
use svarog_render::{
    FfmpegRenderer, Fit, Launch, Mixdown, OutputPreset, RenderJob, RenderOutput, Renderer, Stem,
};
use svarog_timeline::{
    Clip, Duck, FrameRate, IdGen, Level, Master, MediaRef, TimeRange, Timecode, Timeline,
    TimelineSettings, TrackId, TrackKind,
};

mod common;
#[path = "mixdown/guide.rs"]
mod guide;

use common::{run, temp_dir};

type TestResult = Result<(), Box<dyn StdError>>;
type Built<T> = Result<T, Box<dyn StdError>>;

/// La voix et la musique, de deux fréquences et de deux niveaux.
const VOICE: (&str, f64) = ("0.15*sin(2*PI*440*t)", 440.0);
const MUSIC: (&str, f64) = ("0.5*sin(2*PI*1000*t)", 1_000.0);

/// Le montage de test, ses pistes de son, l'index et le dossier.
struct Bench {
    binaries: FfmpegBinaries,
    dir: PathBuf,
    timeline: Timeline,
    index: MediaIndex,
    voice: TrackId,
    music: TrackId,
}

fn at(num: i64, den: u32) -> Built<Timecode> {
    Ok(Timecode::new(num, den)?)
}

/// Écrit `file` dans `dir` : quatre secondes de l'entrée lavfi `source`.
fn write(binaries: &FfmpegBinaries, dir: &Path, (file, source): (&str, &str)) -> Built<PathBuf> {
    let path = dir.join(file);
    let mut command = Command::new(binaries.ffmpeg());
    command.args(["-hide_banner", "-nostdin", "-v", "error", "-y"]);
    command.args(["-f", "lavfi", "-i", source, "-t", "4"]);
    if Path::new(file)
        .extension()
        .is_some_and(|extension| extension == "mkv")
    {
        command.args([
            "-c:v",
            "libx264",
            "-preset",
            "ultrafast",
            "-pix_fmt",
            "yuv420p",
        ]);
    } else {
        command.args(["-c:a", "pcm_f32le"]);
    }
    command.arg(&path);
    run(command, file)?;
    Ok(path)
}

/// Le montage sur `media`, l'image, la voix et la musique, et ses pistes.
fn montage(media: &[MediaRef]) -> Built<(Timeline, [TrackId; 3])> {
    let base = NonZeroU32::new(48_000).ok_or("base nulle")?;
    let mut timeline = Timeline::new(TimelineSettings::new(base, FrameRate::FPS_25, (160, 120))?);
    let tracks = [
        timeline.add_track(TrackKind::Video, "V1")?,
        timeline.add_track(TrackKind::Audio, "Voix")?,
        timeline.add_track(TrackKind::Audio, "Musique")?,
    ];
    let spans = [(0, 4, 0), (0, 2, 1), (0, 4, 0)];
    for ((track, medium), (start, end, position)) in tracks.iter().zip(media).zip(spans) {
        let source = TimeRange::new(at(start, 1)?, at(end - start, 1)?)?;
        let mut clip = Clip::new(timeline.fresh()?, medium, source, at(position, 1)?)?;
        if *track == tracks[2] {
            clip.fade_in = at(1, 2)?;
        }
        timeline.add_clip(*track, clip)?;
    }
    let music = timeline.track_mut(tracks[2]).ok_or("musique absente")?;
    music.duck = Some(Duck {
        under: tracks[1],
        depth: Level::new(12)?,
    });
    Ok((timeline, tracks))
}

/// Le montage, ses médias écrits et sondés ; `None` sans ffmpeg.
fn bench(test: &str) -> Built<Option<Bench>> {
    let Some(binaries) = common::ffmpeg(test)? else {
        return Ok(None);
    };
    let dir = temp_dir(test)?;
    let sound = |(expression, _): (&str, f64)| format!("aevalsrc={expression}:s=48000:c=stereo");
    let files = [
        ("image.mkv", "testsrc=size=160x120:rate=25".to_owned()),
        ("voix.wav", sound(VOICE)),
        ("musique.wav", sound(MUSIC)),
    ];
    let prober = FfprobeProber::new(binaries.ffprobe().to_path_buf(), Duration::from_secs(30));
    let (mut index, mut ids) = (MediaIndex::default(), IdGen::new());
    let mut media = Vec::new();
    for (file, source) in &files {
        let path = write(&binaries, &dir, (file, source))?;
        let id = index.import(&prober, &mut ids, &path)?;
        media.push(index.media_ref(id).ok_or("média absent")?);
    }
    let (timeline, tracks) = montage(&media)?;
    Ok(Some(Bench {
        binaries,
        dir,
        timeline,
        index,
        voice: tracks[1],
        music: tracks[2],
    }))
}

impl Bench {
    /// Rend le montage dans `file` sous `preset`, sur `range`, sous
    /// `mixdown`.
    fn export(
        &self,
        (file, preset): (&str, OutputPreset),
        range: Option<TimeRange>,
        mixdown: Mixdown,
    ) -> Built<PathBuf> {
        let path = self.dir.join(file);
        let output = RenderOutput {
            path: path.clone(),
            preset,
            prefer_hardware: false,
            subtitles: None,
            fit: Fit::Exact,
        };
        let timeline: Timeline = serde_json::from_value(serde_json::to_value(&self.timeline)?)?;
        let index = Arc::new(self.index.clone());
        let job = RenderJob::new(Arc::new(timeline), index, output, range)?.with_mixdown(mixdown);
        let sink = Arc::new(common::Recorder::watching());
        let launch = Launch {
            id: common::render_id(1)?,
            job,
            sink: Arc::clone(&sink) as _,
            cancel: Arc::new(sink.stop()),
        };
        let runtime = common::runtime()?;
        let renderer = runtime.block_on(FfmpegRenderer::new(
            self.binaries.clone(),
            runtime.handle().clone(),
            ProxyPolicy::default().max_height,
        ));
        renderer.start(launch)?.wait()?;
        Ok(path)
    }

    /// Le son de `file`, en mono à 48 kHz, échantillon par échantillon.
    fn samples(&self, file: &Path) -> Built<Vec<f32>> {
        let mut command = Command::new(self.binaries.ffmpeg());
        command.args(["-hide_banner", "-nostdin", "-v", "error"]);
        // Un sinus pur en flottant aligne assez d'octets 0x47 tous les 188
        // pour que la sonde de ffmpeg 9 y voie un flux MPEG-TS, qu'elle
        // préfère au RIFF : le format se dit.
        if file.extension().is_some_and(|extension| extension == "wav") {
            command.args(["-f", "wav"]);
        }
        let decoded = command
            .arg("-i")
            .arg(file)
            .args([
                "-map", "0:a", "-ac", "1", "-ar", "48000", "-f", "f32le", "-",
            ])
            .output()?;
        if !decoded.status.success() {
            return Err(String::from_utf8_lossy(&decoded.stderr).into_owned().into());
        }
        let (words, _) = decoded.stdout.as_chunks::<4>();
        Ok(words.iter().map(|word| f32::from_le_bytes(*word)).collect())
    }
}

/// L'énergie de `samples` à `frequency`, sous une fenêtre de Hann.
fn energy(samples: &[f32], frequency: f64) -> f64 {
    let count = f64::from(u32::try_from(samples.len()).unwrap_or(u32::MAX));
    let step = 2.0 * std::f64::consts::PI * frequency / 48_000.0;
    let (mut real, mut imaginary) = (0.0, 0.0);
    for (rank, sample) in (0_u32..).zip(samples) {
        let phase = f64::from(rank);
        let hann = 0.5 - 0.5 * (2.0 * std::f64::consts::PI * phase / count).cos();
        let weighted = f64::from(*sample) * hann;
        real += weighted * (step * phase).cos();
        imaginary -= weighted * (step * phase).sin();
    }
    real * real + imaginary * imaginary
}

/// L'écart, en décibels, entre la somme de `stems` et `mix`.
fn gap([voice, music]: [&[f32]; 2], mix: &[f32]) -> f64 {
    let (mut residue, mut signal) = (0.0, 0.0);
    for ((voice, music), mixed) in voice.iter().zip(music).zip(mix) {
        residue += f64::from(voice + music - mixed).powi(2);
        signal += f64::from(*mixed).powi(2);
    }
    decibels(residue / signal)
}

/// `ratio` en décibels.
fn decibels(ratio: f64) -> f64 {
    10.0 * ratio.log10()
}

#[test]
fn a_silenced_track_is_absent_from_the_mix_and_the_others_stay() -> TestResult {
    let Some(bench) = bench("sans-musique")? else {
        return Ok(());
    };
    let whole = bench.export(
        ("complet.mov", OutputPreset::ProResProxy),
        None,
        Mixdown::default(),
    )?;
    let silenced = Mixdown {
        silenced: vec![bench.music],
        stems: Vec::new(),
        audition: false,
    };
    let without = bench.export(("sans.mov", OutputPreset::ProResProxy), None, silenced)?;
    let (whole, without) = (bench.samples(&whole)?, bench.samples(&without)?);
    let music = decibels(energy(&without, MUSIC.1) / energy(&whole, MUSIC.1));
    let voice = decibels(energy(&without, VOICE.1) / energy(&whole, VOICE.1));
    eprintln!("sans musique : musique {music:.1} dB, voix {voice:+.2} dB du mélange entier");
    assert!(music < -60.0, "la musique s'entend encore : {music:.1} dB");
    assert!(voice.abs() < 0.1, "la voix a changé : {voice:+.2} dB");
    std::fs::remove_dir_all(&bench.dir)?;
    Ok(())
}

#[test]
fn the_stems_added_together_give_back_the_mix_on_the_rendered_range() -> TestResult {
    let Some(bench) = bench("pistes-separees")? else {
        return Ok(());
    };
    let range = Some(TimeRange::new(at(1, 1)?, at(3, 1)?)?);
    let stems = [(bench.voice, "voix"), (bench.music, "musique")].map(|(track, name)| Stem {
        track,
        path: bench.dir.join(format!("mix.stem.{name}.wav")),
    });
    let mixdown = Mixdown {
        silenced: Vec::new(),
        stems: stems.to_vec(),
        audition: false,
    };
    let mix = bench.export(("mix.mov", OutputPreset::ProResProxy), range, mixdown)?;
    let mix = bench.samples(&mix)?;
    let (voice, music) = (
        bench.samples(&stems[0].path)?,
        bench.samples(&stems[1].path)?,
    );
    assert_eq!(
        (voice.len(), music.len()),
        (144_000, 144_000),
        "trois secondes"
    );
    let gap = gap([&voice, &music], &mix);
    let alone = decibels(energy(&voice, MUSIC.1) / energy(&music, MUSIC.1));
    eprintln!(
        "pistes séparées : somme à {gap:.1} dB du mélange, musique dans la voix {alone:.1} dB"
    );
    assert!(
        gap < -40.0,
        "la somme des pistes s'écarte du mélange : {gap:.1} dB"
    );
    assert!(
        alone < -60.0,
        "la piste de la voix porte la musique : {alone:.1} dB"
    );
    std::fs::remove_dir_all(&bench.dir)?;
    Ok(())
}

#[test]
fn the_master_measures_what_remains_once_a_track_is_silenced() -> TestResult {
    let Some(mut bench) = bench("master-sans-musique")? else {
        return Ok(());
    };
    bench
        .timeline
        .set_master(Master::new(Some(-140), Some(-10))?);
    let silenced = Mixdown {
        silenced: vec![bench.music],
        stems: Vec::new(),
        audition: false,
    };
    let out = bench.export(("sans.mp4", OutputPreset::YouTube1080p), None, silenced)?;
    let meter = FfmpegLoudnessMeter::new(
        bench.binaries.ffmpeg().to_path_buf(),
        Duration::from_secs(60),
    );
    let levels = meter.measure_mix(&out)?;
    eprintln!(
        "master sans musique : {} LUFS (dixièmes)",
        levels.integrated
    );
    assert!(
        (levels.integrated + 140).abs() <= 5,
        "sonie : {}",
        levels.integrated
    );
    std::fs::remove_dir_all(&bench.dir)?;
    Ok(())
}
