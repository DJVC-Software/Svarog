//! Les pics audio des fixtures de `just fixtures` (docs/INGENIERIE.md
//! § 3.5) : le sinus en entier, sur une plage, en un seau, en plus de
//! seaux qu'il n'a d'échantillons ; le premier flux d'un conteneur vidéo ;
//! les refus (sans son, plage hors durée, source disparue, délai).
//!
//! Le sinus de `lavfi` n'est pas à pleine échelle : `sine` génère des
//! entiers 16 bits d'amplitude 4096 (`AMPLITUDE` dans `asrc_sine.c`), soit
//! 1/8. Mesuré une fois sur `sine-440-10s.wav` par `astats` : crête
//! −18,06 dB (4095/32768 = 0,12497), efficace −21,07 dB (0,08837). Les
//! attendus sont donc 0,125 et 0,125/√2 = 0,08839, à 1 % près, et non
//! 1,0 et 0,707 ; le rapport efficace/crête, lui, est bien 1/√2.
//!
//! Cent seaux sur dix secondes : 4 800 échantillons, quarante-quatre
//! périodes entières à 440 Hz, l'efficace d'un seau est celui du sinus.
//! Un seau qui coupe une période le décale (mille seaux : ±1,1 %).
//!
//! Sans `ffmpeg` sur le poste, il n'y a rien à lire et les tests rendent
//! `Ok(())` ; avec `ffmpeg` mais sans fixtures, ils échouent en disant quoi
//! lancer : la CI génère toujours les fixtures avant de tester.

use std::error::Error as StdError;
use std::num::NonZeroUsize;
use std::path::{Path, PathBuf};
use std::process;
use std::time::Duration;

use svarog_media::{AudioSource, Error, FfmpegWaveformExtractor, FfprobeProber, MediaIndex, Peak};
use svarog_timeline::{IdGen, MediaId, TimeRange, Timecode};

type TestResult = Result<(), Box<dyn StdError>>;

/// Amplitude du sinus de lavfi : 4096/32768.
const AMPLITUDE: f32 = 0.125;

/// Valeur efficace d'un sinus d'amplitude 1/8 : 1/(8√2).
const RMS: f32 = 0.088_388_35;

/// À 1 % près.
const TOLERANCE: f32 = 0.01;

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

// `FIXTURES_DIR` est le réglage de `scripts/fixtures.sh` ; sinon
// `target/fixtures` à la racine du workspace.
fn fixtures_dir() -> PathBuf {
    std::env::var_os("FIXTURES_DIR").map_or_else(
        || Path::new(env!("CARGO_MANIFEST_DIR")).join("../../target/fixtures"),
        PathBuf::from,
    )
}

/// Ce qu'un test a sous la main : l'index d'une fixture et l'extracteur.
struct Bench {
    index: MediaIndex,
    id: MediaId,
    extractor: FfmpegWaveformExtractor,
}

/// `None` : pas de ffmpeg sur ce poste, rien à lire.
fn bench(fixture: &str) -> Result<Option<Bench>, Box<dyn StdError>> {
    if !ffmpeg_installed() {
        return Ok(None);
    }
    let dir = fixtures_dir();
    if !dir.join("corrupt.mp4").is_file() {
        return Err(format!(
            "fixtures absentes de {} : lancer `just fixtures`",
            dir.display()
        )
        .into());
    }
    let prober = FfprobeProber::new(PathBuf::from("ffprobe"), Duration::from_secs(30));
    let mut index = MediaIndex::default();
    let id = index.import(&prober, &mut IdGen::new(), &dir.join(fixture))?;
    Ok(Some(Bench {
        index,
        id,
        extractor: FfmpegWaveformExtractor::new(PathBuf::from("ffmpeg"), Duration::from_secs(60)),
    }))
}

impl Bench {
    fn source(&self) -> Result<AudioSource<'_>, Box<dyn StdError>> {
        let entry = self
            .index
            .entry(self.id)
            .ok_or("média importé absent de l'index")?;
        Ok(AudioSource::from(entry))
    }

    fn waveform(
        &self,
        range: Option<TimeRange>,
        buckets: usize,
    ) -> Result<Vec<Peak>, Box<dyn StdError>> {
        let buckets = NonZeroUsize::new(buckets).ok_or("zéro seau")?;
        Ok(self.extractor.waveform(self.source()?, range, buckets)?)
    }
}

fn range(start: i64, duration: i64) -> Result<TimeRange, Box<dyn StdError>> {
    Ok(TimeRange::new(
        Timecode::new(start, 1)?,
        Timecode::new(duration, 1)?,
    )?)
}

/// `|actual − expected| ≤ 1 % de |expected|`.
fn within(actual: f32, expected: f32) -> bool {
    (actual - expected).abs() <= expected.abs() * TOLERANCE
}

/// Chaque seau a la crête et l'efficace du sinus, à 1 % près.
fn assert_sine(peaks: &[Peak]) {
    for (index, peak) in peaks.iter().enumerate() {
        assert!(
            within(peak.max, AMPLITUDE) && within(peak.min, -AMPLITUDE) && within(peak.rms, RMS),
            "seau {index} : {peak:?}, attendu ±{AMPLITUDE} et efficace {RMS} à 1 % près"
        );
    }
}

#[test]
fn every_bucket_of_the_sine_peaks_at_one_eighth_with_rms_at_one_eighth_over_root_two() -> TestResult
{
    let Some(bench) = bench("sine-440-10s.wav")? else {
        return Ok(());
    };
    let peaks = bench.waveform(None, 100)?;
    assert_eq!(peaks.len(), 100);
    assert_sine(&peaks);
    Ok(())
}

#[test]
fn a_range_gives_the_same_peaks_on_its_own_samples() -> TestResult {
    let Some(bench) = bench("sine-440-10s.wav")? else {
        return Ok(());
    };
    let peaks = bench.waveform(Some(range(2, 1)?), 10)?;
    assert_eq!(peaks.len(), 10);
    assert_sine(&peaks);
    Ok(())
}

#[test]
fn one_bucket_gives_the_peaks_of_the_whole_media() -> TestResult {
    let Some(bench) = bench("sine-440-10s.wav")? else {
        return Ok(());
    };
    let peaks = bench.waveform(None, 1)?;
    assert_eq!(peaks.len(), 1);
    assert_sine(&peaks);
    Ok(())
}

#[test]
fn more_buckets_than_samples_gives_one_bucket_per_sample() -> TestResult {
    let Some(bench) = bench("sine-440-10s.wav")? else {
        return Ok(());
    };
    // Une milliseconde à 48 kHz : 48 échantillons, jamais 100 seaux.
    let millisecond = TimeRange::new(Timecode::new(2, 1)?, Timecode::new(1, 1_000)?)?;
    let peaks = bench.waveform(Some(millisecond), 100)?;
    assert_eq!(peaks.len(), 48);
    for peak in &peaks {
        assert!(
            within(peak.min, peak.max) && within(peak.rms, peak.max.abs()),
            "un seau d'un échantillon : {peak:?}"
        );
    }
    Ok(())
}

#[test]
fn the_first_audio_stream_of_a_video_container_is_read() -> TestResult {
    let Some(bench) = bench("testsrc-1080p-10s.mp4")? else {
        return Ok(());
    };
    let peaks = bench.waveform(None, 100)?;
    assert_eq!(peaks.len(), 100);
    // L'AAC déborde sur le premier seau (crête à 0,145 mesurée) ; l'efficace
    // ne bouge pas.
    for (index, peak) in peaks.iter().enumerate() {
        assert!(within(peak.rms, RMS), "seau {index} : {peak:?}");
    }
    Ok(())
}

#[test]
fn a_fixture_without_audio_is_unsupported_before_any_process() -> TestResult {
    let Some(bench) = bench("testsrc-720p-noaudio-5s.mp4")? else {
        return Ok(());
    };
    // Un ffmpeg qui n'existe pas : si l'extraction le lançait, elle
    // échouerait autrement qu'en `Unsupported`.
    let absent = FfmpegWaveformExtractor::new(PathBuf::from("ffmpeg-absent"), Duration::ZERO);
    let result = absent.waveform(bench.source()?, None, NonZeroUsize::MIN);
    match result {
        Err(Error::Unsupported { path, reason }) => {
            assert_eq!(path, bench.source()?.path);
            assert_eq!(reason, "aucun flux audio");
        }
        other => return Err(format!("attendu Unsupported, obtenu {other:?}").into()),
    }
    Ok(())
}

#[test]
fn a_range_past_the_duration_is_unsupported_before_any_process() -> TestResult {
    let Some(bench) = bench("sine-440-10s.wav")? else {
        return Ok(());
    };
    let absent = FfmpegWaveformExtractor::new(PathBuf::from("ffmpeg-absent"), Duration::ZERO);
    let result = absent.waveform(bench.source()?, Some(range(9, 2)?), NonZeroUsize::MIN);
    match result {
        Err(Error::Unsupported { reason, .. }) => assert_eq!(
            reason,
            "plage [00:00:09.000, 00:00:11.000) hors de la durée 00:00:10.000"
        ),
        other => return Err(format!("attendu Unsupported, obtenu {other:?}").into()),
    }
    Ok(())
}

#[test]
fn a_source_that_moved_since_the_probe_is_not_found() -> TestResult {
    let Some(bench) = bench("sine-440-10s.wav")? else {
        return Ok(());
    };
    let entry = bench
        .index
        .entry(bench.id)
        .ok_or("média importé absent de l'index")?;
    let moved = fixtures_dir().join("moved.wav");
    let source = AudioSource {
        path: &moved,
        info: &entry.info,
        fingerprint: &entry.fingerprint,
    };
    match bench.extractor.waveform(source, None, NonZeroUsize::MIN) {
        Err(Error::NotFound { path }) => assert_eq!(path, moved),
        other => return Err(format!("attendu NotFound, obtenu {other:?}").into()),
    }
    Ok(())
}

#[test]
fn a_zero_timeout_kills_ffmpeg_and_reports_timeout() -> TestResult {
    let Some(bench) = bench("sine-440-10s.wav")? else {
        return Ok(());
    };
    let hasty = FfmpegWaveformExtractor::new(PathBuf::from("ffmpeg"), Duration::ZERO);
    match hasty.waveform(bench.source()?, None, NonZeroUsize::MIN) {
        Err(Error::Timeout { path }) => assert_eq!(path, bench.source()?.path),
        other => return Err(format!("attendu Timeout, obtenu {other:?}").into()),
    }
    Ok(())
}
