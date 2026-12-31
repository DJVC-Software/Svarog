//! La détection de scènes sur des fixtures que chaque test génère lui-même
//! par `ffmpeg -f lavfi` dans un dossier temporaire (docs/INGENIERIE.md
//! § 3.5) : deux couleurs enchaînées, une seule coupe à la jonction ; un
//! motif sans coupe, rien ; un média sans image, refusé sans processus ;
//! délai dépassé. Aucun média binaire dans le dépôt, et rien de `just
//! fixtures` : le média est sondé et indexé par le vrai ffprobe.
//!
//! Les couleurs sont le noir et le blanc : le score de `scdet` ne regarde
//! que la luminance, et deux teintes vives de même clarté (rouge, bleu)
//! passent sous le seuil d'usage. Sans `ffmpeg` sur le poste, il n'y a rien
//! à détecter et les tests rendent `Ok(())`.

use std::error::Error as StdError;
use std::fs;
use std::io;
use std::path::{Path, PathBuf};
use std::process;
use std::time::Duration;

use svarog_media::{
    Error, FfmpegSceneDetector, FfprobeProber, MediaEntry, MediaIndex, SceneThreshold,
};
use svarog_timeline::{IdGen, Timecode};

type TestResult = Result<(), Box<dyn StdError>>;

/// Les fixtures sont à 25 i/s : une trame vaut 40 ms.
const FRAME: (i64, u32) = (1, 25);

const BLACK_THEN_WHITE: &[&str] = &[
    "-f",
    "lavfi",
    "-i",
    "color=c=black:size=320x240:rate=25:duration=3",
    "-f",
    "lavfi",
    "-i",
    "color=c=white:size=320x240:rate=25:duration=3",
    "-filter_complex",
    "[0:v][1:v]concat=n=2:v=1:a=0[v]",
    "-map",
    "[v]",
    "-c:v",
    "libx264",
    "-preset",
    "veryfast",
    "-pix_fmt",
    "yuv420p",
];

const TESTSRC: &[&str] = &[
    "-f",
    "lavfi",
    "-i",
    "testsrc=size=320x240:rate=25:duration=3",
    "-c:v",
    "libx264",
    "-preset",
    "veryfast",
    "-pix_fmt",
    "yuv420p",
];

const SINE: &[&str] = &[
    "-f",
    "lavfi",
    "-i",
    "sine=frequency=440:sample_rate=48000:duration=1",
    "-ac",
    "1",
    "-c:a",
    "pcm_s16le",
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
    let dir =
        std::env::temp_dir().join(format!("svarog-media-scenes-{}-{name}", std::process::id()));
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
    detector: FfmpegSceneDetector,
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
        detector: FfmpegSceneDetector::new(PathBuf::from("ffmpeg"), Duration::from_secs(60)),
        dir,
    }))
}

impl Bench {
    fn cleanup(self) -> io::Result<()> {
        fs::remove_dir_all(self.dir)
    }
}

/// `|actual − seconds| ≤ 1 trame`, à 25 i/s.
fn within_a_frame(actual: Timecode, seconds: i64) -> Result<bool, Box<dyn StdError>> {
    let frame = Timecode::new(FRAME.0, FRAME.1)?;
    let gap = actual.checked_sub(Timecode::new(seconds, 1)?)?;
    Ok(gap <= frame && gap >= Timecode::new(-FRAME.0, FRAME.1)?)
}

#[test]
fn two_colours_in_a_row_give_exactly_one_cut_at_the_junction() -> TestResult {
    let Some(bench) = bench("cut", BLACK_THEN_WHITE, "black-white.mp4")? else {
        return Ok(());
    };
    let cuts = bench
        .detector
        .scene_cuts(&bench.entry, SceneThreshold::default())?;
    let [cut] = cuts.as_slice() else {
        return Err(format!("attendu une coupe, obtenu {cuts:?}").into());
    };
    assert!(
        within_a_frame(*cut, 3)?,
        "coupe à {cut:?} s, attendu 3 s à une trame près"
    );
    bench.cleanup()?;
    Ok(())
}

#[test]
fn at_threshold_one_the_same_junction_is_no_cut() -> TestResult {
    let Some(bench) = bench("strict", BLACK_THEN_WHITE, "black-white.mp4")? else {
        return Ok(());
    };
    let cuts = bench
        .detector
        .scene_cuts(&bench.entry, SceneThreshold::new(1.0)?)?;
    assert_eq!(cuts, vec![], "le seuil atteint ffmpeg");
    bench.cleanup()?;
    Ok(())
}

#[test]
fn a_moving_test_pattern_has_no_cut() -> TestResult {
    let Some(bench) = bench("nocut", TESTSRC, "testsrc.mp4")? else {
        return Ok(());
    };
    let cuts = bench
        .detector
        .scene_cuts(&bench.entry, SceneThreshold::default())?;
    assert_eq!(cuts, vec![]);
    bench.cleanup()?;
    Ok(())
}

#[test]
fn a_media_without_video_is_unsupported_before_any_process() -> TestResult {
    let Some(bench) = bench("novideo", SINE, "sine.wav")? else {
        return Ok(());
    };
    // Un ffmpeg qui n'existe pas : si la détection le lançait, elle
    // échouerait autrement qu'en `Unsupported`.
    let absent = FfmpegSceneDetector::new(PathBuf::from("ffmpeg-absent"), Duration::from_secs(1));
    match absent.scene_cuts(&bench.entry, SceneThreshold::default()) {
        Err(Error::Unsupported { path, reason }) => {
            assert_eq!(path, bench.entry.path);
            assert_eq!(reason, "aucun flux vidéo");
        }
        other => return Err(format!("attendu Unsupported, obtenu {other:?}").into()),
    }
    bench.cleanup()?;
    Ok(())
}

#[test]
fn a_zero_timeout_kills_ffmpeg_and_reports_timeout() -> TestResult {
    let Some(bench) = bench("timeout", BLACK_THEN_WHITE, "black-white.mp4")? else {
        return Ok(());
    };
    let hasty = FfmpegSceneDetector::new(PathBuf::from("ffmpeg"), Duration::ZERO);
    match hasty.scene_cuts(&bench.entry, SceneThreshold::default()) {
        Err(Error::Timeout { path }) => assert_eq!(path, bench.entry.path),
        other => return Err(format!("attendu Timeout, obtenu {other:?}").into()),
    }
    bench.cleanup()?;
    Ok(())
}
