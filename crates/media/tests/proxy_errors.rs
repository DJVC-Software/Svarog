//! Ce que le générateur de proxys refuse, sur les fixtures de `just
//! fixtures` (docs/INGENIERIE.md § 3.5) : une source sans image, avant
//! tout processus — la seule chose qu'il juge, si une source mérite un
//! proxy est la politique du service —, un délai dépassé, une source
//! disparue — et ce que chaque refus laisse : rien. Les proxys rendus sont
//! dans `proxy.rs`.
//!
//! Sans `ffmpeg` sur le poste, il n'y a rien à produire et les tests
//! rendent `Ok(())` ; avec `ffmpeg` mais sans fixtures, ils échouent en
//! disant quoi lancer : la CI génère toujours les fixtures avant de tester.

use std::error::Error as StdError;
use std::fs;
use std::io;
use std::path::{Path, PathBuf};
use std::process;
use std::time::Duration;

use svarog_media::{
    Error, FfmpegProxyMaker, FfprobeProber, MediaEntry, MediaIndex, ProxyMaker, ProxyPolicy,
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

// Un dossier par test, dans le dossier temporaire du système : aucune
// dépendance de test, et deux tests ne se marchent pas dessus.
fn temp_dir(name: &str) -> io::Result<PathBuf> {
    let dir = std::env::temp_dir().join(format!(
        "svarog-media-proxy-errors-{}-{name}",
        std::process::id()
    ));
    fs::create_dir_all(&dir)?;
    Ok(dir)
}

/// L'entrée d'index de la fixture `fixture` de `just fixtures`, et un
/// dossier de sortie pour `test` ; `None` sans ffmpeg sur ce poste.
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

fn maker(ffmpeg: &str, policy: ProxyPolicy, timeout: Duration) -> FfmpegProxyMaker {
    FfmpegProxyMaker::new(PathBuf::from(ffmpeg), policy, timeout)
}

fn assert_empty(dir: &Path) -> TestResult {
    assert_eq!(fs::read_dir(dir)?.count(), 0, "rien ne reste");
    Ok(())
}

#[test]
fn a_source_without_image_is_unsupported_before_any_process() -> TestResult {
    let Some((sound, out)) = imported("noimage", "sine-440-10s.wav")? else {
        return Ok(());
    };
    // Un ffmpeg qui n'existe pas : si la demande le lançait, elle
    // échouerait autrement qu'en `Unsupported`.
    let absent = maker(
        "ffmpeg-absent",
        ProxyPolicy::default(),
        Duration::from_secs(1),
    );
    match absent.write_proxy(&sound, &out.join("proxy.mp4")) {
        Err(Error::Unsupported { path, reason }) => {
            assert_eq!(path, sound.path);
            assert_eq!(reason, "aucun flux vidéo");
        }
        other => return Err(format!("attendu Unsupported, obtenu {other:?}").into()),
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
    let hasty = maker("ffmpeg", ProxyPolicy::default(), Duration::ZERO);
    match hasty.write_proxy(&entry, &out.join("proxy.mp4")) {
        Err(Error::Timeout { path }) => assert_eq!(path, entry.path),
        other => return Err(format!("attendu Timeout, obtenu {other:?}").into()),
    }
    assert_empty(&out)?;
    fs::remove_dir_all(out)?;
    Ok(())
}

#[test]
fn a_source_that_moved_since_the_import_is_not_found() -> TestResult {
    let Some((entry, out)) = imported("moved", "testsrc-4k-5s.mp4")? else {
        return Ok(());
    };
    let gone = out.join("gone.mp4");
    let moved = MediaEntry {
        path: gone.clone(),
        ..entry
    };
    match maker("ffmpeg", ProxyPolicy::default(), Duration::from_secs(1))
        .write_proxy(&moved, &out.join("proxy.mp4"))
    {
        Err(Error::NotFound { path }) => assert_eq!(path, gone),
        other => return Err(format!("attendu NotFound, obtenu {other:?}").into()),
    }
    assert_empty(&out)?;
    fs::remove_dir_all(out)?;
    Ok(())
}
