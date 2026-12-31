//! La détection de silences sur des fixtures que chaque test génère
//! lui-même par `ffmpeg -f lavfi` dans un dossier temporaire
//! (docs/INGENIERIE.md § 3.5) : un sinus coupé d'une seconde de silence à
//! trois secondes, détectée à ±50 ms ; un sinus continu, rien ; un silence
//! qui court jusqu'à la fin, fermé à la durée ; un média sans son, refusé
//! sans processus ; délai dépassé. Aucun média binaire dans le dépôt, et
//! rien de `just fixtures` : le média est sondé et indexé par le vrai
//! ffprobe.
//!
//! Le silence est `anullsrc`, des zéros exacts, bien sous −40 dBFS ; le
//! sinus de `lavfi` culmine à −18 dBFS, bien au-dessus. Les ±50 ms
//! absorbent ce que `silencedetect` mesure par blocs d'échantillons : sur
//! ces fixtures, il annonce 2,999979 et 4,000042. Sans `ffmpeg` sur le
//! poste, il n'y a rien à détecter et les tests rendent `Ok(())`.

use std::error::Error as StdError;
use std::fs;
use std::io;
use std::path::{Path, PathBuf};
use std::process;
use std::time::Duration;

use svarog_media::{
    AudioSource, Error, FfmpegSilenceDetector, FfprobeProber, MediaEntry, MediaIndex,
    SilenceThreshold,
};
use svarog_timeline::{IdGen, TimeRange, Timecode};

type TestResult = Result<(), Box<dyn StdError>>;

/// ±50 ms : la tolérance du critère d'acceptation.
const TOLERANCE: (i64, u32) = (1, 20);

const SINE_GAP_SINE: &[&str] = &[
    "-f",
    "lavfi",
    "-i",
    "sine=frequency=440:sample_rate=48000:duration=3",
    "-f",
    "lavfi",
    "-i",
    "anullsrc=r=48000:cl=mono:d=1",
    "-f",
    "lavfi",
    "-i",
    "sine=frequency=440:sample_rate=48000:duration=3",
    "-filter_complex",
    "[0:a][1:a][2:a]concat=n=3:v=0:a=1[a]",
    "-map",
    "[a]",
    "-ac",
    "1",
    "-c:a",
    "pcm_s16le",
];

const SINE_THEN_GAP: &[&str] = &[
    "-f",
    "lavfi",
    "-i",
    "sine=frequency=440:sample_rate=48000:duration=3",
    "-f",
    "lavfi",
    "-i",
    "anullsrc=r=48000:cl=mono:d=2",
    "-filter_complex",
    "[0:a][1:a]concat=n=2:v=0:a=1[a]",
    "-map",
    "[a]",
    "-ac",
    "1",
    "-c:a",
    "pcm_s16le",
];

const SINE: &[&str] = &[
    "-f",
    "lavfi",
    "-i",
    "sine=frequency=440:sample_rate=48000:duration=3",
    "-ac",
    "1",
    "-c:a",
    "pcm_s16le",
];

const TESTSRC: &[&str] = &[
    "-f",
    "lavfi",
    "-i",
    "testsrc=size=320x240:rate=25:duration=2",
    "-c:v",
    "libx264",
    "-preset",
    "veryfast",
    "-pix_fmt",
    "yuv420p",
];

// Oracle indépendant de l'adaptateur : le système résout `ffmpeg` sur le
// `PATH`, ou ne le trouve pas.
fn ffmpeg_installed() -> bool {
    process::Command::new("ffmpeg")
        .arg("-version")
        .stdout(process::Stdio::null())
        .stderr(process::Stdio::null())
        .status()
        .is_ok()
}

// Un dossier par test, dans le dossier temporaire du système : aucune
// dépendance de test, et deux tests ne se marchent pas dessus.
fn temp_dir(name: &str) -> io::Result<PathBuf> {
    let dir = std::env::temp_dir().join(format!(
        "svarog-media-silences-{}-{name}",
        std::process::id()
    ));
    fs::create_dir_all(&dir)?;
    Ok(dir)
}

/// Écrit `name` dans `dir` avec les arguments `recipe`, par le ffmpeg du
/// `PATH` — pas celui de l'adaptateur.
fn generate(dir: &Path, name: &str, recipe: &[&str]) -> Result<PathBuf, Box<dyn StdError>> {
    let out = dir.join(name);
    let status = process::Command::new("ffmpeg")
        .args(["-hide_banner", "-loglevel", "error", "-y"])
        .args(recipe)
        .arg(&out)
        .status()?;
    if !status.success() {
        return Err(format!("génération de {name} : ffmpeg terminé avec {status}").into());
    }
    Ok(out)
}

/// Ce qu'un test a sous la main : l'entrée d'index de sa fixture, le
/// détecteur, et son dossier.
struct Bench {
    entry: MediaEntry,
    detector: FfmpegSilenceDetector,
    dir: PathBuf,
}

/// `None` : pas de ffmpeg sur ce poste, rien à détecter.
fn bench(test: &str, recipe: &[&str], name: &str) -> Result<Option<Bench>, Box<dyn StdError>> {
    if !ffmpeg_installed() {
        return Ok(None);
    }
    let dir = temp_dir(test)?;
    let path = generate(&dir, name, recipe)?;
    let prober = FfprobeProber::new(PathBuf::from("ffprobe"), Duration::from_secs(30));
    let mut index = MediaIndex::default();
    let id = index.import(&prober, &mut IdGen::new(), &path)?;
    let entry = index
        .entry(id)
        .ok_or("média importé absent de l'index")?
        .clone();
    Ok(Some(Bench {
        entry,
        detector: FfmpegSilenceDetector::new(PathBuf::from("ffmpeg"), Duration::from_secs(60)),
        dir,
    }))
}

impl Bench {
    fn silences(&self) -> Result<Vec<TimeRange>, Error> {
        self.detector
            .silences(AudioSource::from(&self.entry), SilenceThreshold::default())
    }

    fn cleanup(self) -> io::Result<()> {
        fs::remove_dir_all(self.dir)
    }
}

/// `|actual − seconds| ≤ 50 ms`.
fn within_tolerance(actual: Timecode, seconds: i64) -> Result<bool, Box<dyn StdError>> {
    let tolerance = Timecode::new(TOLERANCE.0, TOLERANCE.1)?;
    let gap = actual.checked_sub(Timecode::new(seconds, 1)?)?;
    Ok(gap <= tolerance && gap >= Timecode::new(-TOLERANCE.0, TOLERANCE.1)?)
}

/// Le seul silence de `silences`, borné par `[start, end)` à 50 ms près.
fn assert_one_silence(
    silences: &[TimeRange],
    start: i64,
    end: i64,
) -> Result<(), Box<dyn StdError>> {
    let [silence] = silences else {
        return Err(format!("attendu un silence, obtenu {silences:?}").into());
    };
    assert!(
        within_tolerance(silence.start(), start)? && within_tolerance(silence.end(), end)?,
        "silence {silence:?}, attendu [{start} s, {end} s) à 50 ms près"
    );
    Ok(())
}

#[test]
fn a_second_of_silence_inserted_at_three_seconds_is_detected_within_fifty_milliseconds()
-> TestResult {
    let Some(bench) = bench("gap", SINE_GAP_SINE, "sine-gap-sine.wav")? else {
        return Ok(());
    };
    assert_one_silence(&bench.silences()?, 3, 4)?;
    bench.cleanup()?;
    Ok(())
}

#[test]
fn a_continuous_sine_has_no_silence() -> TestResult {
    let Some(bench) = bench("none", SINE, "sine.wav")? else {
        return Ok(());
    };
    assert_eq!(bench.silences()?, vec![]);
    bench.cleanup()?;
    Ok(())
}

#[test]
fn a_silence_running_to_the_end_stops_at_the_probed_duration() -> TestResult {
    let Some(bench) = bench("tail", SINE_THEN_GAP, "sine-gap.wav")? else {
        return Ok(());
    };
    let silences = bench.silences()?;
    assert_one_silence(&silences, 3, 5)?;
    assert!(
        silences
            .iter()
            .all(|silence| silence.end() <= bench.entry.info.duration),
        "{silences:?} au-delà de la durée {:?}",
        bench.entry.info.duration
    );
    bench.cleanup()?;
    Ok(())
}

#[test]
fn a_gap_shorter_than_the_minimum_duration_is_not_a_silence() -> TestResult {
    let Some(bench) = bench("short", SINE_GAP_SINE, "sine-gap-sine.wav")? else {
        return Ok(());
    };
    // Deux secondes de creux exigées, une seule dans la fixture.
    let strict = SilenceThreshold::new(-40, Timecode::new(2, 1)?)?;
    let silences = bench
        .detector
        .silences(AudioSource::from(&bench.entry), strict)?;
    assert_eq!(silences, vec![], "la durée minimale atteint ffmpeg");
    bench.cleanup()?;
    Ok(())
}

#[test]
fn a_media_without_audio_is_unsupported_before_any_process() -> TestResult {
    let Some(bench) = bench("noaudio", TESTSRC, "testsrc.mp4")? else {
        return Ok(());
    };
    // Un ffmpeg qui n'existe pas : si la détection le lançait, elle
    // échouerait autrement qu'en `Unsupported`.
    let absent = FfmpegSilenceDetector::new(PathBuf::from("ffmpeg-absent"), Duration::from_secs(1));
    match absent.silences(AudioSource::from(&bench.entry), SilenceThreshold::default()) {
        Err(Error::Unsupported { path, reason }) => {
            assert_eq!(path, bench.entry.path);
            assert_eq!(reason, "aucun flux audio");
        }
        other => return Err(format!("attendu Unsupported, obtenu {other:?}").into()),
    }
    bench.cleanup()?;
    Ok(())
}

#[test]
fn a_zero_timeout_kills_ffmpeg_and_reports_timeout() -> TestResult {
    let Some(bench) = bench("timeout", SINE, "sine.wav")? else {
        return Ok(());
    };
    let hasty = FfmpegSilenceDetector::new(PathBuf::from("ffmpeg"), Duration::ZERO);
    match hasty.silences(AudioSource::from(&bench.entry), SilenceThreshold::default()) {
        Err(Error::Timeout { path }) => assert_eq!(path, bench.entry.path),
        other => return Err(format!("attendu Timeout, obtenu {other:?}").into()),
    }
    bench.cleanup()?;
    Ok(())
}
