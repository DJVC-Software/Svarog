//! Détection des binaires : un faux ffmpeg qui répond ce qu'on lui dicte,
//! puis le vrai ffmpeg du poste s'il y en a un (docs/INGENIERIE.md § 3.5).

use std::collections::BTreeMap;
use std::error::Error as StdError;
use std::fs;
use std::io;
use std::path::PathBuf;
use std::time::Duration;

use svarog_media::{BinariesError as Error, FfmpegBinaries, Version};
use svarog_platform::config::{Config, Sources};
use svarog_platform::process::{self, Command};

type TestResult = Result<(), Box<dyn StdError>>;

const OLD_BANNER: &str =
    "ffmpeg version 4.4.2-0ubuntu0.22.04.1 Copyright (c) 2000-2021 the FFmpeg developers";
const SNAPSHOT_BANNER: &str =
    "ffmpeg version N-118000-g0123abc Copyright (c) 2000-2026 the FFmpeg developers";
const RECENT_BANNER: &str = "ffmpeg version 7.1.1 Copyright (c) 2000-2025 the FFmpeg developers";

// Un répertoire par test, dans le dossier temporaire du système, qui porte un
// `ffmpeg` et un `ffprobe` répondant `banner` quoi qu'on leur demande :
// `.cmd` sous Windows, script `sh` ailleurs. Aucun binaire dans le dépôt.
fn fake_binaries(name: &str, banner: &str) -> io::Result<PathBuf> {
    let dir = std::env::temp_dir().join(format!("svarog-media-fake-{}-{name}", std::process::id()));
    fs::create_dir_all(&dir)?;
    for program in ["ffmpeg", "ffprobe"] {
        write_fake(&dir, program, banner)?;
    }
    Ok(dir)
}

#[cfg(windows)]
fn write_fake(dir: &std::path::Path, program: &str, banner: &str) -> io::Result<()> {
    fs::write(
        dir.join(format!("{program}.cmd")),
        format!("@echo off\r\necho {banner}\r\n"),
    )
}

#[cfg(not(windows))]
fn write_fake(dir: &std::path::Path, program: &str, banner: &str) -> io::Result<()> {
    use std::os::unix::fs::PermissionsExt;
    let path = dir.join(program);
    fs::write(&path, format!("#!/bin/sh\nprintf '%s\\n' '{banner}'\n"))?;
    fs::set_permissions(&path, fs::Permissions::from_mode(0o755))?;
    runnable(&path)
}

// Le script écrit, un processus qu'un test voisin lance au même moment a
// pu hériter, entre son fork et son exec, du descripteur qui l'écrivait :
// tant qu'il le tient, exécuter le script échoue en « Text file busy »
// (ETXTBSY), et l'épreuve tombait au hasard (SV-385). Le script n'est rendu
// qu'une fois lancé une fois sans cette erreur ; l'héritier exécute son
// propre programme en quelques millisecondes.
#[cfg(not(windows))]
fn runnable(path: &std::path::Path) -> io::Result<()> {
    for _ in 0..200 {
        match std::process::Command::new(path).output() {
            Err(error) if error.kind() == io::ErrorKind::ExecutableFileBusy => {
                std::thread::sleep(Duration::from_millis(5));
            }
            other => return other.map(drop),
        }
    }
    Err(io::Error::from(io::ErrorKind::ExecutableFileBusy))
}

fn config_pointing_at(dir: &std::path::Path) -> Config {
    let mut config = Config::default();
    config.paths.ffmpeg = Some(dir.to_path_buf());
    config
}

#[tokio::test]
async fn a_fake_ffmpeg_4_4_named_by_svarog_ffmpeg_dir_is_too_old() -> TestResult {
    let dir = fake_binaries("too-old", OLD_BANNER)?;
    let sources = Sources {
        env: BTreeMap::from([(
            "SVAROG_FFMPEG_DIR".to_owned(),
            dir.to_string_lossy().into_owned(),
        )]),
        file: None,
    };
    let result = FfmpegBinaries::discover(&Config::load(&sources)?).await;
    match result {
        Err(Error::TooOld { found, required }) => {
            assert_eq!(found, Version { major: 4, minor: 4 });
            assert_eq!(required, Version { major: 7, minor: 0 });
        }
        other => return Err(format!("attendu TooOld, obtenu {other:?}").into()),
    }
    fs::remove_dir_all(dir)?;
    Ok(())
}

#[tokio::test]
async fn a_banner_without_version_number_is_unparseable() -> TestResult {
    let dir = fake_binaries("snapshot", SNAPSHOT_BANNER)?;
    let result = FfmpegBinaries::discover(&config_pointing_at(&dir)).await;
    match result {
        Err(Error::Unparseable { output }) => assert_eq!(output, SNAPSHOT_BANNER),
        other => return Err(format!("attendu Unparseable, obtenu {other:?}").into()),
    }
    fs::remove_dir_all(dir)?;
    Ok(())
}

#[tokio::test]
async fn a_recent_ffmpeg_without_any_filter_names_the_first_missing_one() -> TestResult {
    let dir = fake_binaries("no-filters", RECENT_BANNER)?;
    let result = FfmpegBinaries::discover(&config_pointing_at(&dir)).await;
    match result {
        // Premier filtre du tableau de `ffmpeg_bin`, et de SV-051.
        Err(Error::MissingFilter { name }) => assert_eq!(name, "xfade"),
        other => return Err(format!("attendu MissingFilter, obtenu {other:?}").into()),
    }
    fs::remove_dir_all(dir)?;
    Ok(())
}

// Oracle indépendant de la détection : le système résout `ffmpeg` sur le
// `PATH` et rend la bannière. `None` : pas de ffmpeg sur ce poste.
async fn installed_banner() -> Result<Option<String>, process::Error> {
    match Command::new("ffmpeg", ["-version"], Duration::from_secs(30))
        .run()
        .await
    {
        Ok(output) => Ok(String::from_utf8_lossy(&output.stdout)
            .lines()
            .next()
            .map(str::to_owned)),
        Err(process::Error::Spawn { .. }) => Ok(None),
        Err(other) => Err(other),
    }
}

#[tokio::test]
async fn the_installed_ffmpeg_is_found_on_the_path_with_its_version_and_catalogs() -> TestResult {
    let Some(banner) = installed_banner().await? else {
        // Sans ffmpeg sur le poste il n'y a rien à confronter ; la CI, elle,
        // l'installe toujours.
        return Ok(());
    };
    match FfmpegBinaries::discover(&Config::default()).await {
        Ok(binaries) => {
            assert!(
                binaries.ffmpeg().is_absolute(),
                "{}",
                binaries.ffmpeg().display()
            );
            assert_eq!(binaries.ffmpeg().parent(), binaries.ffprobe().parent());
            assert!(banner.contains(&binaries.version().to_string()), "{banner}");
            assert!(binaries.has_filter("xfade"));
            assert!(binaries.has_filter("scale"));
            assert!(!binaries.has_filter("no_such_filter"));
            assert!(binaries.has_encoder("rawvideo"));
            assert!(
                !binaries.has_encoder("xfade"),
                "un filtre n'est pas un encodeur"
            );
        }
        // Un ffmpeg installé mais ancien est un constat, pas un défaut du
        // détecteur : la version rapportée doit être celle de la bannière.
        Err(Error::TooOld { found, required }) => {
            assert!(found < required, "{found} < {required}");
            assert!(banner.contains(&found.to_string()), "{banner}");
        }
        Err(other) => return Err(other.into()),
    }
    Ok(())
}
