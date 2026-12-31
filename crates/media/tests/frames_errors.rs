//! Ce que l'extraction de trames refuse, sur les fixtures de `just
//! fixtures` (docs/INGENIERIE.md § 3.5) : instant hors durée, instant après
//! la dernière image, média sans flux vidéo, fichier corrompu, ffmpeg qui
//! échoue, binaire disparu, fichier absent, délai. Les trames rendues sont
//! dans `frames.rs`.
//!
//! Sans `ffmpeg` sur le poste, il n'y a rien à extraire et les tests rendent
//! `Ok(())` — sauf celui du binaire disparu, qui n'en lance aucun ; avec
//! `ffmpeg` mais sans fixtures, ils échouent en disant quoi lancer : la CI
//! génère toujours les fixtures avant de tester.

use std::error::Error as StdError;
use std::path::{Path, PathBuf};
use std::process;
use std::time::Duration;

use svarog_media::{Error, FfmpegFrameSource, FfprobeProber, FrameSize, FrameSource};
use svarog_timeline::Timecode;

type TestResult = Result<(), Box<dyn StdError>>;

/// Une source de trames et le dossier des fixtures.
type Source = (FfmpegFrameSource<FfprobeProber>, PathBuf);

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

/// Source sur `ffmpeg` du `PATH` avec `timeout` ; `None` sans ffmpeg sur ce
/// poste.
fn source(ffmpeg: &str, timeout: Duration) -> Result<Option<Source>, Box<dyn StdError>> {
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
    let source = FfmpegFrameSource::new(PathBuf::from(ffmpeg), prober, timeout);
    Ok(Some((source, dir)))
}

fn seconds(num: i64, den: u32) -> Result<Timecode, Box<dyn StdError>> {
    Ok(Timecode::new(num, den)?)
}

#[test]
fn an_instant_at_or_past_the_duration_is_unsupported() -> TestResult {
    let Some((source, dir)) = source("ffmpeg", Duration::from_secs(30))? else {
        return Ok(());
    };
    let path = dir.join("testsrc-1080p-10s.mp4");
    for t in [seconds(10, 1)?, seconds(11, 1)?] {
        match source.frame_at(&path, t, FrameSize::Proxy) {
            Err(Error::Unsupported {
                path: reported,
                reason,
            }) => {
                assert_eq!(reported, path);
                assert_eq!(reason, format!("instant {t} hors de la durée 00:00:10.000"));
            }
            other => return Err(format!("attendu Unsupported, obtenu {other:?}").into()),
        }
    }
    Ok(())
}

#[test]
fn an_instant_after_the_last_image_but_within_the_duration_is_unsupported() -> TestResult {
    let Some((source, dir)) = source("ffmpeg", Duration::from_secs(30))? else {
        return Ok(());
    };
    let path = dir.join("testsrc-1080p-10s.mp4");
    // La dernière image est à 9,96 s ; le conteneur dure 10 s.
    match source.frame_at(&path, seconds(999, 100)?, FrameSize::Proxy) {
        Err(Error::Unsupported { reason, .. }) => {
            assert_eq!(reason, "aucune image à l'instant 00:00:09.990");
        }
        other => return Err(format!("attendu Unsupported, obtenu {other:?}").into()),
    }
    Ok(())
}

#[test]
fn a_media_without_video_stream_is_unsupported() -> TestResult {
    let Some((source, dir)) = source("ffmpeg", Duration::from_secs(30))? else {
        return Ok(());
    };
    let path = dir.join("sine-440-10s.wav");
    match source.frame_at(&path, seconds(1, 1)?, FrameSize::Native) {
        Err(Error::Unsupported {
            path: reported,
            reason,
        }) => {
            assert_eq!(reported, path);
            assert_eq!(reason, "aucun flux vidéo");
        }
        other => return Err(format!("attendu Unsupported, obtenu {other:?}").into()),
    }
    Ok(())
}

#[test]
fn a_truncated_mp4_is_unreadable() -> TestResult {
    let Some((source, dir)) = source("ffmpeg", Duration::from_secs(30))? else {
        return Ok(());
    };
    let path = dir.join("corrupt.mp4");
    match source.frame_at(&path, seconds(1, 1)?, FrameSize::Native) {
        Err(Error::Unreadable { path: reported, .. }) => assert_eq!(reported, path),
        other => return Err(format!("attendu Unreadable, obtenu {other:?}").into()),
    }
    Ok(())
}

#[test]
fn a_failing_ffmpeg_is_unreadable_and_quotes_the_end_of_its_stderr() -> TestResult {
    // ffprobe ne connaît pas les options de ffmpeg : il refuse la ligne de
    // commande, code non nul, cause sur stderr — un ffmpeg qui échoue après
    // une sonde réussie, ce qu'aucune fixture ne provoque.
    let Some((wrong, dir)) = source("ffprobe", Duration::from_secs(30))? else {
        return Ok(());
    };
    let path = dir.join("testsrc-720p-noaudio-5s.mp4");
    match wrong.frame_at(&path, seconds(1, 1)?, FrameSize::Thumbnail) {
        Err(Error::Unreadable {
            path: reported,
            source,
        }) => {
            assert_eq!(reported, path);
            let detail = source.to_string();
            assert!(detail.len() <= 200, "{} octets : {detail}", detail.len());
            assert!(detail.contains("Option not found"), "{detail}");
        }
        other => return Err(format!("attendu Unreadable, obtenu {other:?}").into()),
    }
    Ok(())
}

#[test]
fn a_missing_file_is_not_found() -> TestResult {
    let Some((source, dir)) = source("ffmpeg", Duration::from_secs(30))? else {
        return Ok(());
    };
    let path = dir.join("nonexistent.mp4");
    match source.frame_at(&path, seconds(1, 1)?, FrameSize::Native) {
        Err(Error::NotFound { path: reported }) => assert_eq!(reported, path),
        other => return Err(format!("attendu NotFound, obtenu {other:?}").into()),
    }
    Ok(())
}

/// Un ffprobe disparu depuis la détection — une mise à jour a déplacé son
/// répertoire — rend `Unreadable`, qui nomme le programme et jamais le
/// répertoire qui le portait : un chemin du poste, hors des racines du
/// serveur MCP, dont le refus sort tel quel à l'agent (SV-149).
///
/// Aucun ffmpeg n'est lancé : le programme n'existe pas, et le média est
/// un fichier quelconque, puisque la sonde vérifie sa présence d'abord.
#[test]
fn a_vanished_ffprobe_is_unreadable_without_naming_its_directory() -> TestResult {
    let gone = Path::new(env!("CARGO_TARGET_TMPDIR")).join("sv149-binaires-disparus");
    let prober = FfprobeProber::new(gone.join("ffprobe"), Duration::from_secs(30));
    let source = FfmpegFrameSource::new(gone.join("ffmpeg"), prober, Duration::from_secs(30));
    let media = Path::new(env!("CARGO_MANIFEST_DIR")).join("Cargo.toml");
    match source.frame_at(&media, seconds(1, 1)?, FrameSize::Thumbnail) {
        Err(error @ Error::Unreadable { .. }) => {
            let message = error.to_string();
            assert!(message.contains("lancer ffprobe"), "{message}");
            assert!(!message.contains("sv149-binaires-disparus"), "{message}");
        }
        other => return Err(format!("attendu Unreadable, obtenu {other:?}").into()),
    }
    Ok(())
}

#[test]
fn a_zero_timeout_kills_ffmpeg_and_reports_timeout() -> TestResult {
    let Some((hasty, dir)) = source("ffmpeg", Duration::ZERO)? else {
        return Ok(());
    };
    let path = dir.join("testsrc-4k-5s.mp4");
    match hasty.frame_at(&path, seconds(2, 1)?, FrameSize::Native) {
        Err(Error::Timeout { path: reported }) => assert_eq!(reported, path),
        other => return Err(format!("attendu Timeout, obtenu {other:?}").into()),
    }
    Ok(())
}
