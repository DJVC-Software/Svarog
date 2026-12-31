//! L'extraction audio sur les fixtures de `just fixtures`
//! (docs/INGENIERIE.md § 3.5), la sortie vérifiée par le vrai ffprobe : WAV
//! 16 kHz mono pour la transcription, FLAC 48 kHz stéréo, fixture sans son,
//! délai dépassé, source disparue. Les extraits vont au chemin que le test
//! donne, dans un dossier temporaire ; l'extrait servi sans processus à la
//! seconde demande est celui du cache, dans `cache_adapters.rs`.
//!
//! Sans `ffmpeg` sur le poste, il n'y a rien à extraire et les tests rendent
//! `Ok(())` ; avec `ffmpeg` mais sans fixtures, ils échouent en disant quoi
//! lancer : la CI génère toujours les fixtures avant de tester.

use std::error::Error as StdError;
use std::fs;
use std::io;
use std::num::{NonZeroU8, NonZeroU32};
use std::path::{Path, PathBuf};
use std::process;
use std::time::Duration;

use svarog_media::{
    AudioFormat, AudioSource, AudioSpec, Error, FfmpegAudioExtractor, FfprobeProber, MediaIndex,
    Prober, Stream,
};
use svarog_timeline::{IdGen, MediaId, Timecode};

type TestResult = Result<(), Box<dyn StdError>>;

/// Le flux de l'extrait tel que ffprobe le voit : codec, fréquence, canaux.
type Probed = (String, u32, u8);

/// Les fixtures durent un nombre entier de secondes ; l'extrait aussi, à
/// une trame de 25 i/s près.
const FRAME: (i64, u32) = (1, 25);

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

/// Ce qu'un test a sous la main : l'index d'une fixture, l'extracteur, la
/// sonde qui vérifie la sortie, un dossier de sortie à lui.
struct Bench {
    index: MediaIndex,
    id: MediaId,
    extractor: FfmpegAudioExtractor,
    prober: FfprobeProber,
    out: PathBuf,
}

/// `None` : pas de ffmpeg sur ce poste, rien à extraire.
fn bench(test: &str, fixture: &str) -> Result<Option<Bench>, Box<dyn StdError>> {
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
        extractor: FfmpegAudioExtractor::new(PathBuf::from("ffmpeg"), Duration::from_secs(60)),
        prober,
        out: temp_dir(test)?,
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

    /// `extract.<extension>` dans le dossier du test.
    fn output(&self, spec: AudioSpec) -> PathBuf {
        self.out
            .join(format!("extract.{}", spec.format.extension()))
    }

    fn extract(&self, spec: AudioSpec) -> Result<PathBuf, Box<dyn StdError>> {
        let output = self.output(spec);
        self.extractor.write_audio(self.source()?, spec, &output)?;
        Ok(output)
    }

    /// Le seul flux de l'extrait, sondé par ffprobe, et sa durée.
    fn probe(&self, path: &Path) -> Result<(Probed, Timecode), Box<dyn StdError>> {
        let info = self.prober.probe(path)?;
        let [
            Stream::Audio {
                codec,
                sample_rate,
                channels,
                ..
            },
        ] = info.streams.as_slice()
        else {
            return Err(format!("attendu un seul flux audio, obtenu {:?}", info.streams).into());
        };
        Ok(((codec.clone(), *sample_rate, *channels), info.duration))
    }

    fn cleanup(self) -> io::Result<()> {
        fs::remove_dir_all(self.out)
    }
}

// Un dossier par test, dans le dossier temporaire du système : aucune
// dépendance de test, et deux tests ne se marchent pas dessus.
fn temp_dir(name: &str) -> io::Result<PathBuf> {
    let dir =
        std::env::temp_dir().join(format!("svarog-media-audio-{}-{name}", std::process::id()));
    fs::create_dir_all(&dir)?;
    Ok(dir)
}

fn spec(sample_rate: u32, channels: u8, format: AudioFormat) -> Result<AudioSpec, String> {
    Ok(AudioSpec {
        sample_rate: NonZeroU32::new(sample_rate).ok_or("fréquence nulle")?,
        channels: NonZeroU8::new(channels).ok_or("canal nul")?,
        format,
    })
}

/// `|actual − seconds| ≤ 1 trame`, à 25 i/s.
fn within_a_frame(actual: Timecode, seconds: i64) -> Result<bool, Box<dyn StdError>> {
    let frame = Timecode::new(FRAME.0, FRAME.1)?;
    let gap = actual.checked_sub(Timecode::new(seconds, 1)?)?;
    Ok(gap <= frame && gap >= Timecode::new(-FRAME.0, FRAME.1)?)
}

#[test]
fn the_1080p_fixture_gives_a_16khz_mono_pcm_s16le_wav_of_the_same_length() -> TestResult {
    let Some(bench) = bench("wav", "testsrc-1080p-10s.mp4")? else {
        return Ok(());
    };
    let path = bench.extract(spec(16_000, 1, AudioFormat::Wav)?)?;
    let (stream, duration) = bench.probe(&path)?;
    assert_eq!(stream, ("pcm_s16le".to_owned(), 16_000, 1));
    assert!(
        within_a_frame(duration, 10)?,
        "durée {duration:?} s, attendu 10 s à une trame près"
    );
    bench.cleanup()?;
    Ok(())
}

#[test]
fn the_two_audio_fixture_gives_a_48khz_stereo_flac() -> TestResult {
    let Some(bench) = bench("flac", "testsrc-2audio-5s.mp4")? else {
        return Ok(());
    };
    let path = bench.extract(spec(48_000, 2, AudioFormat::Flac)?)?;
    let (stream, duration) = bench.probe(&path)?;
    assert_eq!(stream, ("flac".to_owned(), 48_000, 2));
    assert!(
        within_a_frame(duration, 5)?,
        "durée {duration:?} s, attendu 5 s à une trame près"
    );
    bench.cleanup()?;
    Ok(())
}

#[test]
fn a_fixture_without_audio_is_unsupported_before_any_process() -> TestResult {
    let Some(bench) = bench("noaudio", "testsrc-720p-noaudio-5s.mp4")? else {
        return Ok(());
    };
    // Un ffmpeg qui n'existe pas : si l'extraction le lançait, elle
    // échouerait autrement qu'en `Unsupported`.
    let absent = FfmpegAudioExtractor::new(PathBuf::from("ffmpeg-absent"), Duration::from_secs(1));
    let spec = spec(16_000, 1, AudioFormat::Wav)?;
    let result = absent.write_audio(bench.source()?, spec, &bench.output(spec));
    match result {
        Err(Error::Unsupported { path, reason }) => {
            assert_eq!(path, bench.source()?.path);
            assert_eq!(reason, "aucun flux audio");
        }
        other => return Err(format!("attendu Unsupported, obtenu {other:?}").into()),
    }
    assert_eq!(fs::read_dir(&bench.out)?.count(), 0, "rien n'a été écrit");
    bench.cleanup()?;
    Ok(())
}

#[test]
fn a_zero_timeout_kills_ffmpeg_reports_timeout_and_leaves_no_partial_file() -> TestResult {
    let Some(bench) = bench("timeout", "testsrc-4k-5s.mp4")? else {
        return Ok(());
    };
    let hasty = FfmpegAudioExtractor::new(PathBuf::from("ffmpeg"), Duration::ZERO);
    let spec = spec(16_000, 1, AudioFormat::Wav)?;
    let result = hasty.write_audio(bench.source()?, spec, &bench.output(spec));
    match result {
        Err(Error::Timeout { path }) => assert_eq!(path, bench.source()?.path),
        other => return Err(format!("attendu Timeout, obtenu {other:?}").into()),
    }
    assert_eq!(
        fs::read_dir(&bench.out)?.count(),
        0,
        "un extrait partiel ne reste pas"
    );
    bench.cleanup()?;
    Ok(())
}

#[test]
fn a_source_that_moved_since_the_probe_is_not_found() -> TestResult {
    let Some(bench) = bench("moved", "sine-440-10s.wav")? else {
        return Ok(());
    };
    let entry = bench
        .index
        .entry(bench.id)
        .ok_or("média importé absent de l'index")?;
    let moved = bench.out.join("moved.wav");
    let source = AudioSource {
        path: &moved,
        info: &entry.info,
        fingerprint: &entry.fingerprint,
    };
    let spec = spec(16_000, 1, AudioFormat::Wav)?;
    let result = bench
        .extractor
        .write_audio(source, spec, &bench.output(spec));
    match result {
        Err(Error::NotFound { path }) => assert_eq!(path, moved),
        other => return Err(format!("attendu NotFound, obtenu {other:?}").into()),
    }
    bench.cleanup()?;
    Ok(())
}
