//! La matrice de `docs/media/compatibilite.md` : chaque cellule « testé »
//! est écrite ici par `ffmpeg -f lavfi` — deux secondes de `testsrc` ou de
//! `sine`, un seul flux — dans un dossier temporaire, puis relue par
//! [`FfprobeProber`] : conteneur, durée, codec du flux (docs/INGENIERIE.md
//! § 3.5). Le tableau lui-même est dans `matrix.rs`, à côté ; un test par
//! ligne, et le message d'un échec nomme la cellule.
//!
//! L'encodeur d'une cellule est cherché dans le catalogue de
//! [`FfmpegBinaries`] : s'il manque sur ce poste, la cellule n'est pas
//! évaluée — le test le dit sur stderr et passe, elle y vaut « attendu ».
//! Sans ffmpeg utilisable (absent, ou sous [`svarog_media::MIN_VERSION`]),
//! la matrice n'est pas évaluée et les tests rendent `Ok(())` en le disant.

// Une cellule non évaluée se dit au lecteur du journal de test ; le test
// n'installe aucun abonné `tracing`, stderr est ce qu'il a.
#![allow(clippy::print_stderr)]

use std::error::Error as StdError;
use std::fs;
use std::io;
use std::path::PathBuf;
use std::process;
use std::time::Duration;

use svarog_media::{BinariesError, FfmpegBinaries, FfprobeProber, MediaInfo, Prober, Stream};
use svarog_platform::config::Config;
use svarog_timeline::{FrameRate, Timecode};

use self::matrix::{
    AAC, AV1, Codec, Container, FLAC, H264, HEVC, Kind, MKV, MOV, MP3, MP4, MTS, OPUS, PCM, PRORES,
    VP9, WEBM,
};

mod matrix;

type TestResult = Result<(), Box<dyn StdError>>;

/// Durée de chaque fixture, en secondes.
const SECONDS: i64 = 2;

/// Ce qu'une ligne a sous la main : le ffmpeg vérifié et son catalogue, la
/// sonde sur le ffprobe du même répertoire, un dossier à elle.
struct Bench {
    binaries: FfmpegBinaries,
    prober: FfprobeProber,
    dir: PathBuf,
}

/// `None` : pas de ffmpeg utilisable sur ce poste, matrice non évaluée.
fn bench(row: &str) -> Result<Option<Bench>, Box<dyn StdError>> {
    let runtime = tokio::runtime::Builder::new_current_thread()
        .enable_all()
        .build()?;
    let binaries = match runtime.block_on(FfmpegBinaries::discover(&Config::default())) {
        Ok(binaries) => binaries,
        Err(BinariesError::NotFound { .. }) => {
            eprintln!("compat : ffmpeg absent, matrice non évaluée");
            return Ok(None);
        }
        // La matrice ne promet rien sous la version minimale ; `media` le
        // refuserait de toute façon au démarrage.
        Err(BinariesError::TooOld { found, required }) => {
            eprintln!("compat : ffmpeg {found} sous {required}, matrice non évaluée");
            return Ok(None);
        }
        Err(other) => return Err(other.into()),
    };
    let dir = std::env::temp_dir().join(format!("svarog-media-compat-{}-{row}", process::id()));
    fs::create_dir_all(&dir)?;
    Ok(Some(Bench {
        prober: FfprobeProber::new(binaries.ffprobe().to_path_buf(), Duration::from_secs(30)),
        binaries,
        dir,
    }))
}

impl Bench {
    /// La cellule (conteneur, codec) : écrite puis relue, ou dite non
    /// évaluée si ce ffmpeg n'a pas l'encodeur.
    fn cell(&self, container: &Container, codec: &Codec) -> TestResult {
        if !self.binaries.has_encoder(codec.encoder) {
            eprintln!(
                "compat : {} dans {} non évalué, encodeur {} absent de ce ffmpeg — cellule attendue",
                codec.name, container.ext, codec.encoder
            );
            return Ok(());
        }
        let path = self.generate(container, codec)?;
        let info = self.prober.probe(&path)?;
        assert_cell(&info, container, codec)
    }

    /// Un flux de `codec`, seul, dans `container`, par le ffmpeg vérifié —
    /// pas par un adaptateur.
    fn generate(&self, container: &Container, codec: &Codec) -> Result<PathBuf, Box<dyn StdError>> {
        let out = self.dir.join(format!("{}.{}", codec.name, container.ext));
        let seconds = SECONDS.to_string();
        let source: &[&str] = match codec.kind {
            Kind::Video => &["-i", "testsrc=size=320x240:rate=25", "-an", "-c:v"],
            Kind::Audio => &[
                "-i",
                "sine=frequency=440:sample_rate=48000",
                "-ac",
                "1",
                "-c:a",
            ],
        };
        let status = process::Command::new(self.binaries.ffmpeg())
            .args([
                "-hide_banner",
                "-loglevel",
                "error",
                "-y",
                "-t",
                &seconds,
                "-f",
                "lavfi",
            ])
            .args(source)
            .arg(codec.encoder)
            .args(codec.args)
            .arg(&out)
            .status()?;
        if !status.success() {
            return Err(format!(
                "{} dans {} : ffmpeg terminé avec {status}",
                codec.name, container.ext
            )
            .into());
        }
        Ok(out)
    }

    fn cleanup(self) -> io::Result<()> {
        fs::remove_dir_all(self.dir)
    }
}

/// `|actual − SECONDS| ≤ tolerance`.
fn within(actual: Timecode, tolerance: (i64, u32)) -> Result<bool, Box<dyn StdError>> {
    let margin = Timecode::new(tolerance.0, tolerance.1)?;
    let gap = actual.checked_sub(Timecode::new(SECONDS, 1)?)?;
    Ok(gap <= margin && gap >= Timecode::new(-tolerance.0, tolerance.1)?)
}

fn assert_cell(info: &MediaInfo, container: &Container, codec: &Codec) -> TestResult {
    let cell = format!("{} dans {}", codec.name, container.ext);
    assert!(
        info.container.contains(container.demuxer),
        "{cell} : conteneur {}",
        info.container
    );
    assert!(
        within(info.duration, container.tolerance)?,
        "{cell} : durée {:?} s, attendu {SECONDS} s à {}/{} s près",
        info.duration,
        container.tolerance.0,
        container.tolerance.1
    );
    let [stream] = info.streams.as_slice() else {
        return Err(format!("{cell} : attendu un seul flux, obtenu {:?}", info.streams).into());
    };
    assert_stream(stream, codec, &cell)
}

/// Le seul flux de la cellule : le codec attendu, aux dimensions ou à la
/// fréquence de la source lavfi. Ni format de pixels ni disposition des
/// canaux : ils varient selon l'encodeur et la version de ffprobe.
fn assert_stream(stream: &Stream, codec: &Codec, cell: &str) -> TestResult {
    match (codec.kind, stream) {
        (
            Kind::Video,
            Stream::Video {
                codec: name,
                width,
                height,
                frame_rate,
                ..
            },
        ) => {
            assert_eq!(name, codec.name, "{cell}");
            assert_eq!((*width, *height), (320, 240), "{cell}");
            assert_eq!(*frame_rate, FrameRate::FPS_25, "{cell}");
        }
        (
            Kind::Audio,
            Stream::Audio {
                codec: name,
                sample_rate,
                channels,
                ..
            },
        ) => {
            assert_eq!(name, codec.name, "{cell}");
            assert_eq!((*sample_rate, *channels), (48_000, 1), "{cell}");
        }
        _ => {
            return Err(format!(
                "{cell} : attendu un flux {:?}, obtenu {stream:?}",
                codec.kind
            )
            .into());
        }
    }
    Ok(())
}

/// Une ligne du tableau : ses cellules « testé », dans l'ordre des colonnes.
fn row(name: &str, container: &Container, codecs: &[&Codec]) -> TestResult {
    let Some(bench) = bench(name)? else {
        return Ok(());
    };
    for codec in codecs {
        bench.cell(container, codec)?;
    }
    bench.cleanup()?;
    Ok(())
}

#[test]
fn mp4_carries_h264_hevc_av1_and_vp9() -> TestResult {
    row("mp4-video", &MP4, &[&H264, &HEVC, &AV1, &VP9])
}

#[test]
fn mov_carries_h264_hevc_and_prores() -> TestResult {
    row("mov-video", &MOV, &[&H264, &HEVC, &PRORES])
}

#[test]
fn mkv_carries_every_video_codec_of_the_matrix() -> TestResult {
    row("mkv-video", &MKV, &[&H264, &HEVC, &AV1, &PRORES, &VP9])
}

#[test]
fn webm_carries_av1_and_vp9() -> TestResult {
    row("webm-video", &WEBM, &[&AV1, &VP9])
}

#[test]
fn mts_carries_h264_and_hevc() -> TestResult {
    row("mts-video", &MTS, &[&H264, &HEVC])
}

#[test]
fn mp4_carries_every_audio_codec_of_the_matrix() -> TestResult {
    row("mp4-audio", &MP4, &[&AAC, &MP3, &OPUS, &PCM, &FLAC])
}

#[test]
fn mov_carries_aac_mp3_and_pcm() -> TestResult {
    row("mov-audio", &MOV, &[&AAC, &MP3, &PCM])
}

#[test]
fn mkv_carries_every_audio_codec_of_the_matrix() -> TestResult {
    row("mkv-audio", &MKV, &[&AAC, &MP3, &OPUS, &PCM, &FLAC])
}

#[test]
fn webm_carries_opus() -> TestResult {
    row("webm-audio", &WEBM, &[&OPUS])
}

#[test]
fn mts_carries_aac_mp3_and_opus() -> TestResult {
    row("mts-audio", &MTS, &[&AAC, &MP3, &OPUS])
}
