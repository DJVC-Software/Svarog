//! LE CRITÈRE de fidélité du mix en direct (SV-469) : sur une épreuve à
//! trois pistes — une voix mono, une musique stéréo sous ses fondus et
//! son panoramique, deux bruitages —, le son que la fenêtre mixe et celui
//! que l'export rend sont égaux à −60 dB près, échantillon par
//! échantillon.
//!
//! Les deux côtés partent des mêmes fichiers, générés par `lavfi` :
//! l'export par le graphe du rendu (`svarog_render::compile`), écrit en
//! PCM 16 bits ; le mix par les sources que le serveur décoderait, du
//! même extracteur (`svarog_media::FfmpegAudioExtractor`), lues par la
//! scène de la même timeline. Sans ffmpeg, rien n'est joué, sauf sous
//! `SVAROG_REQUIRE_FFMPEG`, où c'est un échec.

use std::error::Error;
use std::fs;
use std::num::{NonZeroU8, NonZeroU32};
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::sync::Arc;
use std::time::{Duration, Instant};

use svarog_media::{
    AudioFormat, AudioSpec, AudioWriter, FfmpegAudioExtractor, FfprobeProber, MediaIndex,
};
use svarog_render::{Assets, FontIndex, Input, compile};
use svarog_timeline::{
    Clip, IdGen, MediaId, Pan, TimeRange, Timecode, Timeline, TrackKind, Volume,
};

use super::fixture::{ffmpeg, scene_of, timeline};
use super::mix::{Buffers, Mix};
use super::pcm::Pcm;
use crate::domain::{Source, voices};

type TestResult = Result<(), Box<dyn Error>>;
type Built<T> = Result<T, Box<dyn Error>>;

/// Le plus grand écart admis, en dB de la pleine échelle.
const FLOOR_DB: f64 = -60.0;

fn at(num: i64, den: u32) -> Built<Timecode> {
    Ok(Timecode::new(num, den)?)
}

/// Les trois médias de l'épreuve sous `dir`, importés ; `None` sans
/// ffmpeg.
fn media(dir: &Path) -> Built<Option<(MediaIndex, [MediaId; 3])>> {
    let made = [
        (
            "voix.wav",
            "aevalsrc='0.5*sin(2*PI*220*t)*(0.6+0.4*sin(2*PI*3*t))':s=48000:d=6",
        ),
        (
            "musique.wav",
            "aevalsrc='0.4*sin(2*PI*330*t)|0.4*sin(2*PI*495*t+1)':s=48000:d=8",
        ),
        (
            "bruit.wav",
            "anoisesrc=r=48000:a=0.3:c=pink:seed=7:d=3,aformat=channel_layouts=stereo",
        ),
    ];
    let prober = FfprobeProber::new(PathBuf::from("ffprobe"), Duration::from_secs(30));
    let (mut index, mut ids) = (MediaIndex::default(), IdGen::new());
    let mut imported = Vec::new();
    for (name, source) in made {
        let path = dir.join(name);
        let text = path.to_string_lossy().into_owned();
        if !ffmpeg(&["-f", "lavfi", "-i", source, "-c:a", "pcm_s16le", &text])? {
            return Ok(None);
        }
        imported.push(index.import(&prober, &mut ids, &path)?);
    }
    let ids: [MediaId; 3] = imported.try_into().map_err(|_| "trois médias")?;
    Ok(Some((index, ids)))
}

/// Le clip de `media` lu de `[start, start + length)`, posé en `position`
/// sur `track`, réglé par `tune`.
fn place(
    (timeline, index): (&mut Timeline, &MediaIndex),
    (track, media): (svarog_timeline::TrackId, MediaId),
    (position, start, length): (Timecode, Timecode, Timecode),
    tune: impl FnOnce(&mut Clip) -> TestResult,
) -> TestResult {
    let known = index.media_ref(media).ok_or("média absent")?;
    let mut clip = Clip::new(
        timeline.fresh()?,
        &known,
        TimeRange::new(start, length)?,
        position,
    )?;
    tune(&mut clip)?;
    timeline.add_clip(track, clip)?;
    Ok(())
}

/// Les deux bruitages, dont un poussé, sur `track`.
fn noises(
    (timeline, index): (&mut Timeline, &MediaIndex),
    (track, noise): (svarog_timeline::TrackId, MediaId),
) -> TestResult {
    for (position, volume) in [(at(2, 1)?, 100), (at(22, 5)?, 150)] {
        let both = (&mut *timeline, index);
        place(
            both,
            (track, noise),
            (position, at(12, 25)?, at(1, 1)?),
            |clip| {
                clip.volume = Volume::new(volume)?;
                Ok(())
            },
        )?;
    }
    Ok(())
}

/// L'épreuve : la voix plus forte et à gauche, la musique sous ses fondus
/// sur une piste baissée et à droite, deux bruitages dont un poussé.
fn montage(index: &MediaIndex, [voice, music, noise]: [MediaId; 3]) -> Built<Timeline> {
    let mut timeline = timeline()?;
    // Le rendu veut une image : du noir, d'une piste vidéo vide.
    timeline.add_track(TrackKind::Video, "V1")?;
    let tracks = [
        timeline.add_track(TrackKind::Audio, "voix")?,
        timeline.add_track(TrackKind::Audio, "musique")?,
        timeline.add_track(TrackKind::Audio, "bruitage")?,
    ];
    let both = (&mut timeline, index);
    place(
        both,
        (tracks[0], voice),
        (at(12, 25)?, at(1, 1)?, at(4, 1)?),
        |clip| {
            (clip.volume, clip.pan) = (Volume::new(120)?, Pan::new(-30)?);
            Ok(())
        },
    )?;
    let both = (&mut timeline, index);
    place(
        both,
        (tracks[1], music),
        (at(0, 1)?, at(1, 1)?, at(6, 1)?),
        |clip| {
            (clip.volume, clip.fade_in, clip.fade_out) = (Volume::new(60)?, at(1, 1)?, at(2, 1)?);
            Ok(())
        },
    )?;
    let track = timeline.track_mut(tracks[1]).ok_or("piste musique")?;
    (track.volume, track.pan) = (Volume::new(80)?, Pan::new(20)?);
    noises((&mut timeline, index), (tracks[2], noise))?;
    timeline.check_invariants()?;
    Ok(timeline)
}

/// Le son de `timeline` tel que l'export le rend, en WAV 16 bits sous
/// `dir`, et le temps du rendu.
fn exported(timeline: &Timeline, index: &MediaIndex, dir: &Path) -> Built<(PathBuf, Duration)> {
    let fonts = FontIndex::default();
    let graph = compile(
        timeline,
        Assets {
            media: index,
            fonts: &fonts,
            effects: svarog_render::EffectBook::none(),
        },
        None,
        None,
    )?;
    let script = dir.join("graphe.txt");
    fs::write(&script, graph.to_string())?;
    let output = dir.join("export.wav");
    let mut command = Command::new("ffmpeg");
    command.args(["-hide_banner", "-nostdin", "-v", "error", "-y"]);
    for input in &graph.inputs {
        match input {
            Input::File(path) => command.arg("-i").arg(path),
            _ => return Err("une entrée autre qu'un fichier".into()),
        };
    }
    command.arg("-/filter_complex").arg(&script);
    command
        .args(["-map", &graph.outputs.1.to_string(), "-c:a", "pcm_s16le"])
        .arg(&output);
    command.args(["-map", &graph.outputs.0.to_string(), "-f", "null", "-"]);
    let started = Instant::now();
    let status = command.stdin(Stdio::null()).status()?;
    if !status.success() {
        return Err(format!("export : {status}").into());
    }
    Ok((output, started.elapsed()))
}

/// Les sources de `index` décodées comme le serveur les décode, sous
/// `dir`, nommées comme la scène nomme leurs médias.
fn decoded(index: &MediaIndex, dir: &Path) -> Built<Vec<Source>> {
    let extractor = FfmpegAudioExtractor::new(PathBuf::from("ffmpeg"), Duration::from_secs(30));
    let (Some(sample_rate), Some(channels)) = (NonZeroU32::new(48_000), NonZeroU8::new(2)) else {
        return Err("forme nulle".into());
    };
    let spec = AudioSpec {
        sample_rate,
        channels,
        format: AudioFormat::Wav,
    };
    let mut sources = Vec::new();
    for (id, entry) in index.iter() {
        let media = serde_json::to_string(&id)?;
        let file = dir.join(format!("source-{media}.wav"));
        AudioWriter::write_audio(&extractor, entry, spec, &file)?;
        sources.push(Source {
            media,
            file: Some(file.to_string_lossy().into_owned()),
        });
    }
    Ok(sources)
}

/// Le mix en direct de `timeline` sur `sources`, de bout en bout, en
/// 16 bits stéréo.
fn mixed(timeline: &Timeline, sources: &[Source], frames: usize) -> Built<Vec<u8>> {
    let scene = scene_of(timeline)?;
    let mut mix = Mix::default();
    for voice in voices(&scene, sources, &[]) {
        let pcm = Arc::new(Pcm::wav(Path::new(&voice.source))?);
        mix.voices.push((voice, pcm));
    }
    let mut buffers = Buffers::new(480);
    let mut out = Vec::with_capacity(frames * 4);
    let mut first = 0;
    while out.len() < frames * 4 {
        let count = 480.min(frames - out.len() / 4);
        let bytes = mix.block(i64::try_from(first)?, count, &mut buffers);
        out.extend_from_slice(&buffers.out[..bytes]);
        first += count;
    }
    Ok(out)
}

/// L'écart le plus large entre deux sons 16 bits, en dB de la pleine
/// échelle ; −∞ s'ils sont identiques.
fn widest_db(left: &[u8], right: &[u8]) -> f64 {
    let samples = |bytes: &[u8]| -> Vec<i32> {
        let pairs = bytes.as_chunks::<2>().0.iter();
        pairs
            .map(|pair| i32::from(i16::from_le_bytes(*pair)))
            .collect()
    };
    let (left, right) = (samples(left), samples(right));
    let widest = left
        .iter()
        .zip(&right)
        .map(|(a, b)| (a - b).abs())
        .max()
        .unwrap_or(0);
    20.0 * (f64::from(widest) / 32_768.0).log10()
}

#[test]
// L'écart et le temps du rendu se disent au journal de test : la PR les
// rapporte.
#[allow(clippy::print_stderr)]
fn the_live_mix_equals_the_export_within_sixty_decibels() -> TestResult {
    let dir = std::env::temp_dir().join(format!("svarog-even-{}", std::process::id()));
    fs::create_dir_all(&dir)?;
    let Some((index, ids)) = media(&dir)? else {
        return Ok(());
    };
    let timeline = montage(&index, ids)?;
    let (export, took) = exported(&timeline, &index, &dir)?;
    let export = Pcm::wav(&export)?;
    let frames = usize::try_from(crate::domain::samples(timeline.duration()).ok_or("durée")?)?;
    let mut rendered = vec![0; frames * 4];
    assert_eq!(
        export.read(0, &mut rendered),
        frames,
        "l'export dure le montage"
    );
    let live = mixed(&timeline, &decoded(&index, &dir)?, frames)?;
    let widest = widest_db(&rendered, &live);
    eprintln!(
        "SV-469 : écart mix en direct / export {widest:.1} dB ; son entier rendu en {} ms",
        took.as_millis()
    );
    assert!(widest <= FLOOR_DB, "écart de {widest:.1} dB");
    let loud = widest_db(&rendered, &vec![0; rendered.len()]);
    assert!(loud > -12.0, "l'épreuve sonne : crête à {loud:.1} dB");
    fs::remove_dir_all(&dir)?;
    Ok(())
}
