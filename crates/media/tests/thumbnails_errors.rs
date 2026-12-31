//! Ce que les vignettes refusent, sur les fixtures de `just fixtures`
//! (docs/INGENIERIE.md § 3.5) : média sans image, fichier tronqué, délai
//! dépassé, source disparue — et ce que chaque refus laisse là où on
//! écrivait : rien. Les images rendues sont dans `thumbnails.rs`.
//!
//! Sans `ffmpeg` sur le poste, il n'y a rien à produire et les tests
//! rendent `Ok(())` ; avec `ffmpeg` mais sans fixtures, ils échouent en
//! disant quoi lancer : la CI génère toujours les fixtures avant de tester.

use std::error::Error as StdError;
use std::fs;
use std::io;
use std::num::NonZeroU8;
use std::path::{Path, PathBuf};
use std::process;
use std::time::Duration;

use svarog_media::{
    Error, FfmpegThumbnailer, FfprobeProber, MediaEntry, MediaIndex, ThumbnailFormat, Thumbnailer,
};
use svarog_timeline::IdGen;

type TestResult = Result<(), Box<dyn StdError>>;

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

/// L'entrée d'index de `fixture`, et un dossier de sortie pour `test` ;
/// `None` sans ffmpeg sur ce poste. Le format importe peu ici : aucun
/// test ne va jusqu'à l'encodeur.
fn imported(test: &str, fixture: &str) -> Result<Option<(MediaEntry, PathBuf)>, Box<dyn StdError>> {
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
    let entry = index
        .entry(id)
        .ok_or("média importé absent de l'index")?
        .clone();
    Ok(Some((entry, temp_dir(test)?)))
}

// Un dossier par test, dans le dossier temporaire du système : aucune
// dépendance de test, et deux tests ne se marchent pas dessus.
fn temp_dir(name: &str) -> io::Result<PathBuf> {
    let dir = std::env::temp_dir().join(format!(
        "svarog-media-thumb-errors-{}-{name}",
        std::process::id()
    ));
    fs::create_dir_all(&dir)?;
    Ok(dir)
}

fn thumbnailer(ffmpeg: &str, timeout: Duration) -> FfmpegThumbnailer {
    FfmpegThumbnailer::new(PathBuf::from(ffmpeg), ThumbnailFormat::WebP, timeout)
}

fn count(n: u8) -> Result<NonZeroU8, String> {
    NonZeroU8::new(n).ok_or_else(|| "compte nul".to_owned())
}

fn assert_empty(dir: &Path) -> TestResult {
    assert_eq!(fs::read_dir(dir)?.count(), 0, "rien ne reste");
    Ok(())
}

#[test]
fn a_fixture_without_video_is_unsupported_before_any_process() -> TestResult {
    let Some((entry, out)) = imported("noimage", "sine-440-10s.wav")? else {
        return Ok(());
    };
    // Un ffmpeg qui n'existe pas : si la demande le lançait, elle
    // échouerait autrement qu'en `Unsupported`.
    let absent = thumbnailer("ffmpeg-absent", Duration::from_secs(1));
    let refusals = [
        absent.write_thumbnail(&entry, &out.join("thumb.webp")),
        absent.write_strip(&entry, count(4)?, &out.join("strip-4.webp")),
    ];
    for result in refusals {
        match result {
            Err(Error::Unsupported { path, reason }) => {
                assert_eq!(path, entry.path);
                assert_eq!(reason, "aucun flux vidéo");
            }
            other => return Err(format!("attendu Unsupported, obtenu {other:?}").into()),
        }
    }
    assert_empty(&out)?;
    fs::remove_dir_all(out)?;
    Ok(())
}

#[test]
fn a_truncated_mp4_is_unreadable_and_leaves_no_file() -> TestResult {
    let Some((intact, out)) = imported("corrupt", "testsrc-1080p-10s.mp4")? else {
        return Ok(());
    };
    // La description de la 1080p sur son début tronqué : la sonde a vu
    // une vidéo, ffmpeg ne trouve pas le `moov` et refuse le fichier.
    let truncated = MediaEntry {
        path: fixtures_dir().join("corrupt.mp4"),
        ..intact
    };
    let result = thumbnailer("ffmpeg", Duration::from_secs(30))
        .write_thumbnail(&truncated, &out.join("thumb.webp"));
    match result {
        Err(Error::Unreadable { path, source }) => {
            assert_eq!(path, truncated.path);
            assert!(!source.to_string().is_empty(), "la fin de stderr est citée");
        }
        other => return Err(format!("attendu Unreadable, obtenu {other:?}").into()),
    }
    assert_empty(&out)?;
    fs::remove_dir_all(out)?;
    Ok(())
}

#[test]
fn a_zero_timeout_kills_ffmpeg_reports_timeout_and_leaves_no_partial_file() -> TestResult {
    let Some((entry, out)) = imported("timeout", "testsrc-4k-5s.mp4")? else {
        return Ok(());
    };
    let hasty = thumbnailer("ffmpeg", Duration::ZERO);
    match hasty.write_strip(&entry, count(4)?, &out.join("strip-4.webp")) {
        Err(Error::Timeout { path }) => assert_eq!(path, entry.path),
        other => return Err(format!("attendu Timeout, obtenu {other:?}").into()),
    }
    assert_empty(&out)?;
    fs::remove_dir_all(out)?;
    Ok(())
}

#[test]
fn a_source_that_moved_since_the_import_is_not_found() -> TestResult {
    let Some((entry, out)) = imported("moved", "testsrc-720p-noaudio-5s.mp4")? else {
        return Ok(());
    };
    let moved = MediaEntry {
        path: out.join("moved.mp4"),
        ..entry
    };
    let result = thumbnailer("ffmpeg", Duration::from_secs(30))
        .write_thumbnail(&moved, &out.join("thumb.webp"));
    match result {
        Err(Error::NotFound { path }) => assert_eq!(path, moved.path),
        other => return Err(format!("attendu NotFound, obtenu {other:?}").into()),
    }
    assert_empty(&out)?;
    fs::remove_dir_all(out)?;
    Ok(())
}
