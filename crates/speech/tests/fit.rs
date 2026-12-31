//! L'ajustement sur des WAV générés par `ffmpeg -f lavfi` (sine,
//! docs/INGENIERIE.md § 3.5), la sortie mesurée par le vrai ffprobe :
//! 2,2 s ramenées à 2,0 s par `atempo`, 2,4 s par `rubberband` ou
//! `atempo`, 1,8 s complétées de silence, 2,8 s refusées en `Overflow`, un
//! FLAC rendu en WAV, une synthèse absente. Les fichiers vont dans un
//! dossier temporaire.
//!
//! Une durée seule ne prouve pas l'accélération : couper un sinus de 2,2 s
//! à 2,0 s donne aussi 2,0 s. Chaque fixture est un sinus suivi d'un
//! silence, et le test lit les échantillons : accéléré, le silence de la
//! fin se retrouve dans la sortie, plus court ; coupé, il aurait disparu.
//!
//! Sans `ffmpeg` sur le poste, ou avec un ffmpeg que `media` refuse pour
//! son âge, il n'y a rien à ajuster et les tests rendent `Ok(())`, comme
//! ceux de `media`. Ils tournent sous `#[tokio::test]` : le cas le plus
//! hostile, un port bloquant appelé depuis une tâche.

#![cfg(feature = "ffmpeg")]

use std::error::Error as StdError;
use std::fs;
use std::num::{NonZeroU8, NonZeroU32};
use std::path::{Path, PathBuf};
use std::process;
use std::time::Duration;

use svarog_media::{BinariesError, FfmpegBinaries, FfprobeProber, Prober};
use svarog_platform::config::Config;
use svarog_speech::{
    AudioFormat, AudioSpec, Error, FfmpegFitter, FitOutput, FitPolicy, SynthOutput,
};
use svarog_timeline::{Ratio, TimeRange, Timecode};

type TestResult = Result<(), Box<dyn StdError>>;

/// Le critère du ticket : 2,0 s à 20 ms près.
const TOLERANCE_MS: i64 = 20;
/// Les fixtures : 48 kHz mono, 16 bits — 96 000 octets par seconde.
const SAMPLE_RATE: u32 = 48_000;
const BYTES_PER_SECOND: usize = 96_000;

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

/// Ce qu'un test a sous la main : l'ajusteur, la sonde qui vérifie la
/// sortie, un dossier à lui.
struct Bench {
    fitter: FfmpegFitter,
    prober: FfprobeProber,
    dir: PathBuf,
}

/// `None` : pas de ffmpeg utilisable sur ce poste, rien à ajuster.
async fn bench(test: &str) -> Result<Option<Bench>, Box<dyn StdError>> {
    if !ffmpeg_installed() {
        return Ok(None);
    }
    let binaries = match FfmpegBinaries::discover(&Config::default()).await {
        Ok(binaries) => binaries,
        // Un ffmpeg installé mais ancien est un constat, pas un défaut de
        // l'ajusteur — le runner Ubuntu de la CI en a un, celui d'apt —,
        // et `media` le refuserait de toute façon au démarrage.
        Err(BinariesError::TooOld { .. }) => return Ok(None),
        Err(other) => return Err(other.into()),
    };
    let dir = std::env::temp_dir().join(format!("svarog-speech-fit-{}-{test}", process::id()));
    fs::create_dir_all(&dir)?;
    Ok(Some(Bench {
        prober: FfprobeProber::new(binaries.ffprobe().to_path_buf(), Duration::from_secs(30)),
        fitter: FfmpegFitter::new(binaries, Duration::from_secs(60)),
        dir,
    }))
}

impl Bench {
    /// Un sinus de 440 Hz de `voice` secondes, complété de silence jusqu'à
    /// `total`, écrit sous `name` par le ffmpeg du `PATH` — pas par
    /// l'adaptateur.
    fn sine(&self, name: &str, voice: &str, total: &str) -> Result<PathBuf, Box<dyn StdError>> {
        let path = self.dir.join(name);
        let status = process::Command::new("ffmpeg")
            .args(["-v", "error", "-y", "-f", "lavfi", "-i"])
            .arg(format!(
                "sine=frequency=440:sample_rate={SAMPLE_RATE}:duration={voice}"
            ))
            .args(["-af", &format!("apad=whole_dur={total}")])
            .arg(&path)
            .status()?;
        if !status.success() {
            return Err(format!("ffmpeg lavfi : {status}").into());
        }
        Ok(path)
    }

    /// La synthèse telle que le service la passerait, sa durée déclarée
    /// volontairement fausse : c'est le fichier qui est mesuré.
    fn synth(path: PathBuf, format: AudioFormat) -> Result<SynthOutput, Box<dyn StdError>> {
        Ok(SynthOutput {
            path,
            spec: AudioSpec {
                format,
                ..fixture_spec()?
            },
            duration: Timecode::new(1, 1)?,
            cost: None,
        })
    }

    /// La fixture WAV `voice` + silence jusqu'à `total`, ajustée à 2 s.
    fn fit(&self, voice: &str, total: &str) -> Result<FitOutput, Box<dyn StdError>> {
        let synth = Self::synth(self.sine("s.wav", voice, total)?, AudioFormat::Wav)?;
        Ok(self
            .fitter
            .fit(&synth, two_seconds()?, &FitPolicy::default())?)
    }

    fn duration(&self, path: &Path) -> Result<Timecode, Box<dyn StdError>> {
        Ok(self.prober.probe(path)?.duration)
    }
}

/// Le dossier part avec le banc, qu'une assertion ait échoué ou non : un
/// test rouge ne sème pas de `svarog-speech-fit-*` dans le dossier
/// temporaire du système.
impl Drop for Bench {
    fn drop(&mut self) {
        // Rien à rendre depuis `drop`, et un dossier temporaire qui résiste
        // à l'effacement ne change pas le verdict du test.
        let _ = fs::remove_dir_all(&self.dir);
    }
}

fn two_seconds() -> Result<TimeRange, Box<dyn StdError>> {
    Ok(TimeRange::new(Timecode::new(0, 1)?, Timecode::new(2, 1)?)?)
}

/// `|actual − 2 s| ≤ 20 ms`.
fn within_tolerance(actual: Timecode) -> Result<bool, Box<dyn StdError>> {
    let gap = actual.checked_sub(Timecode::new(2, 1)?)?;
    Ok(gap <= Timecode::new(TOLERANCE_MS, 1_000)? && gap >= Timecode::new(-TOLERANCE_MS, 1_000)?)
}

/// Le bloc `data` d'un WAV est le dernier : les 0,1 s finales du fichier
/// sont du silence, et les 0,1 s entre 1,6 et 1,7 s portent le sinus.
fn assert_ends_in_silence_after_the_voice(path: &Path) -> TestResult {
    let bytes = fs::read(path)?;
    let tenth = BYTES_PER_SECOND / 10;
    let tail = &bytes[bytes.len() - tenth..];
    let voice = &bytes[bytes.len() - 4 * tenth..bytes.len() - 3 * tenth];
    assert!(tail.iter().all(|byte| *byte == 0), "la fin est du silence");
    assert!(
        voice.iter().any(|byte| *byte != 0),
        "le sinus est encore là"
    );
    Ok(())
}

/// Le fichier ajusté : chemin, forme, durée rendue, vitesse.
type Fitted = (PathBuf, AudioSpec, Timecode, Ratio);

/// Les champs de `Fitted` ; une erreur sur `Overflow`.
fn fitted(output: FitOutput) -> Result<Fitted, Box<dyn StdError>> {
    match output {
        FitOutput::Fitted {
            path,
            spec,
            duration,
            stretched_by,
        } => Ok((path, spec, duration, stretched_by)),
        FitOutput::Overflow { ratio } => {
            Err(format!("attendu Fitted, obtenu Overflow {ratio:?}").into())
        }
    }
}

/// La forme des fixtures, et celle que tout fichier ajusté doit avoir :
/// 48 kHz mono dans un WAV.
fn fixture_spec() -> Result<AudioSpec, Box<dyn StdError>> {
    Ok(AudioSpec {
        sample_rate: NonZeroU32::try_from(SAMPLE_RATE)?,
        channels: NonZeroU8::MIN,
        format: AudioFormat::Wav,
    })
}

#[tokio::test]
async fn a_2_2s_wav_fitted_to_2s_lasts_2s_within_20ms_by_atempo() -> TestResult {
    let Some(bench) = bench("atempo").await? else {
        return Ok(());
    };
    // 2 s de sinus puis 0,2 s de silence : accéléré de 11/10, le silence
    // finit à 0,18 s de la fin ; coupé, il n'en resterait rien.
    let (path, spec, reported, stretched_by) = fitted(bench.fit("2", "2.2")?)?;
    assert_eq!(path, bench.dir.join("s-fit.wav"));
    assert_eq!(spec, fixture_spec()?);
    assert_eq!(stretched_by, Ratio::new(11, 10)?);
    let measured = bench.duration(&path)?;
    assert!(
        within_tolerance(measured)?,
        "durée {measured} s, attendu 2 s à 20 ms près"
    );
    assert_eq!(reported, measured, "la durée rendue est celle du fichier");
    assert_ends_in_silence_after_the_voice(&path)?;
    Ok(())
}

#[tokio::test]
async fn a_2_4s_wav_is_fitted_to_2s_beyond_the_atempo_bound() -> TestResult {
    let Some(bench) = bench("rubberband").await? else {
        return Ok(());
    };
    // 2,2 s de sinus puis 0,2 s de silence : accéléré de 6/5, le silence
    // finit à 0,17 s de la fin — 0,14 s avec le retard de `rubberband`.
    let (path, _, _, stretched_by) = fitted(bench.fit("2.2", "2.4")?)?;
    assert_eq!(stretched_by, Ratio::new(6, 5)?);
    let measured = bench.duration(&path)?;
    assert!(
        within_tolerance(measured)?,
        "durée {measured} s, attendu 2 s à 20 ms près"
    );
    assert_ends_in_silence_after_the_voice(&path)?;
    Ok(())
}

#[tokio::test]
async fn a_1_8s_wav_is_padded_with_silence_to_2s_without_stretching() -> TestResult {
    let Some(bench) = bench("pad").await? else {
        return Ok(());
    };
    let (path, _, _, stretched_by) = fitted(bench.fit("1.8", "1.8")?)?;
    assert_eq!(stretched_by, Ratio::default(), "la voix n'est pas ralentie");
    let measured = bench.duration(&path)?;
    assert!(
        within_tolerance(measured)?,
        "durée {measured} s, attendu 2 s à 20 ms près"
    );
    assert_ends_in_silence_after_the_voice(&path)?;
    Ok(())
}

#[tokio::test]
async fn a_ratio_of_1_4_overflows_and_writes_nothing() -> TestResult {
    let Some(bench) = bench("overflow").await? else {
        return Ok(());
    };
    let output = bench.fit("2.8", "2.8")?;
    assert_eq!(
        output,
        FitOutput::Overflow {
            ratio: Ratio::new(7, 5)?
        }
    );
    assert!(
        !bench.dir.join("s-fit.wav").exists(),
        "rien n'est écrit en débordement"
    );
    Ok(())
}

#[tokio::test]
async fn a_synth_file_that_is_missing_is_unreadable_before_any_ffmpeg() -> TestResult {
    let Some(bench) = bench("missing").await? else {
        return Ok(());
    };
    let missing = bench.dir.join("missing.wav");
    let synth = Bench::synth(missing.clone(), AudioFormat::Wav)?;
    let result = bench
        .fitter
        .fit(&synth, two_seconds()?, &FitPolicy::default());
    match result {
        Err(Error::AudioUnreadable { path, .. }) => assert_eq!(path, missing),
        other => return Err(format!("attendu AudioUnreadable, obtenu {other:?}").into()),
    }
    assert_eq!(fs::read_dir(&bench.dir)?.count(), 0, "rien n'a été écrit");
    Ok(())
}

#[tokio::test]
async fn a_flac_synth_comes_out_as_a_wav_and_the_output_says_so() -> TestResult {
    let Some(bench) = bench("flac").await? else {
        return Ok(());
    };
    let synth = Bench::synth(bench.sine("s.flac", "1.8", "1.8")?, AudioFormat::Flac)?;
    let policy = FitPolicy::default();
    let (path, spec, _, _) = fitted(bench.fitter.fit(&synth, two_seconds()?, &policy)?)?;
    assert_eq!(path, bench.dir.join("s-fit.wav"));
    assert_eq!(spec, fixture_spec()?, "la forme est celle du fichier écrit");
    assert_ne!(spec, synth.spec, "pas celle de la synthèse");
    Ok(())
}
