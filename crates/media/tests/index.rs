//! L'index sur de vrais fichiers, sondés par le vrai ffprobe : le même
//! fichier deux fois, sa copie ailleurs, un relien vers un autre fichier,
//! l'aller-retour JSON (docs/INGENIERIE.md § 3.5). Les fixtures sont celles
//! de `just fixtures` ; les copies vont dans un dossier temporaire.
//!
//! Sans `ffprobe` sur le poste, il n'y a rien à sonder et les tests rendent
//! `Ok(())` ; avec `ffprobe` mais sans fixtures, ils échouent en disant quoi
//! lancer : la CI génère toujours les fixtures avant de tester.

use std::error::Error as StdError;
use std::fs;
use std::io;
use std::path::{Path, PathBuf};
use std::process;
use std::time::{Duration, SystemTime, UNIX_EPOCH};

use svarog_media::{Error, FfprobeProber, MediaIndex};
use svarog_timeline::{ClipId, FrameRate, IdGen, MediaId};

type TestResult = Result<(), Box<dyn StdError>>;

// Oracle indépendant de l'adaptateur : le système résout `ffprobe` sur le
// `PATH`, ou ne le trouve pas.
fn ffprobe_installed() -> bool {
    process::Command::new("ffprobe")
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

/// `None` : pas de ffprobe sur ce poste, rien à sonder.
fn prober() -> Result<Option<(FfprobeProber, PathBuf)>, Box<dyn StdError>> {
    if !ffprobe_installed() {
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
    Ok(Some((prober, dir)))
}

// Un dossier par test, dans le dossier temporaire du système : aucune
// dépendance de test, et deux tests ne se marchent pas dessus.
fn temp_dir(name: &str) -> io::Result<PathBuf> {
    let dir =
        std::env::temp_dir().join(format!("svarog-media-index-{}-{name}", std::process::id()));
    fs::create_dir_all(&dir)?;
    Ok(dir)
}

fn unix_now() -> Result<u64, Box<dyn StdError>> {
    Ok(SystemTime::now().duration_since(UNIX_EPOCH)?.as_secs())
}

#[test]
fn importing_the_same_file_twice_gives_one_identifier_and_spends_one() -> TestResult {
    let Some((prober, dir)) = prober()? else {
        return Ok(());
    };
    let path = dir.join("testsrc-720p-noaudio-5s.mp4");
    let mut index = MediaIndex::default();
    let mut ids = IdGen::new();
    let before = unix_now()?;
    let first = index.import(&prober, &mut ids, &path)?;
    let second = index.import(&prober, &mut ids, &path)?;
    assert_eq!(first, second);
    let next: ClipId = ids.fresh()?;
    assert_eq!(
        format!("{next:?}"),
        "ClipId(1)",
        "le second import n'a consommé aucun identifiant"
    );
    let entry = index.entry(first).ok_or("entrée absente")?;
    assert_eq!(entry.path, path);
    assert_eq!(entry.proxy, None);
    assert!(
        (before..=unix_now()?).contains(&entry.imported_at),
        "imported_at {} hors de [{before}, maintenant]",
        entry.imported_at
    );
    Ok(())
}

#[test]
fn a_copy_elsewhere_is_the_same_media_and_takes_over_the_path() -> TestResult {
    let Some((prober, dir)) = prober()? else {
        return Ok(());
    };
    let tmp = temp_dir("copy")?;
    let original = dir.join("sine-440-10s.wav");
    let copy = tmp.join("moved.wav");
    fs::copy(&original, &copy)?;
    let mut index = MediaIndex::default();
    let mut ids = IdGen::new();
    let id = index.import(&prober, &mut ids, &original)?;
    let imported_at = index.entry(id).ok_or("entrée absente")?.imported_at;
    assert_eq!(index.import(&prober, &mut ids, &copy)?, id);
    let entry = index.entry(id).ok_or("entrée absente")?;
    assert_eq!(entry.path, copy, "le dernier chemin importé fait foi");
    assert_eq!(
        entry.imported_at, imported_at,
        "la date du premier import reste"
    );
    fs::remove_dir_all(tmp)?;
    Ok(())
}

#[test]
fn two_different_fixtures_get_two_identifiers_in_import_order() -> TestResult {
    let Some((prober, dir)) = prober()? else {
        return Ok(());
    };
    let mut index = MediaIndex::default();
    let mut ids = IdGen::new();
    let video = index.import(&prober, &mut ids, &dir.join("testsrc-4k-5s.mp4"))?;
    let sound = index.import(&prober, &mut ids, &dir.join("sine-440-10s.wav"))?;
    assert_ne!(video, sound);
    assert!(
        video < sound,
        "l'ordre des identifiants suit l'ordre d'import"
    );
    assert_ne!(
        index.entry(video).map(|entry| entry.fingerprint),
        index.entry(sound).map(|entry| entry.fingerprint)
    );
    Ok(())
}

#[test]
fn relinking_to_a_copy_moves_the_path_and_keeps_the_rest() -> TestResult {
    let Some((prober, dir)) = prober()? else {
        return Ok(());
    };
    let tmp = temp_dir("relink")?;
    let copy = tmp.join("elsewhere.mp4");
    fs::copy(dir.join("testsrc-2audio-5s.mp4"), &copy)?;
    let mut index = MediaIndex::default();
    let mut ids = IdGen::new();
    let id = index.import(&prober, &mut ids, &dir.join("testsrc-2audio-5s.mp4"))?;
    let before = index.entry(id).cloned().ok_or("entrée absente")?;
    index.relink(id, &copy)?;
    let after = index.entry(id).ok_or("entrée absente")?;
    assert_eq!(after.path, copy);
    assert_eq!(after.fingerprint, before.fingerprint);
    assert_eq!(after.info, before.info);
    assert_eq!(after.imported_at, before.imported_at);
    fs::remove_dir_all(tmp)?;
    Ok(())
}

#[test]
fn relinking_to_a_different_file_is_a_fingerprint_mismatch_that_changes_nothing() -> TestResult {
    let Some((prober, dir)) = prober()? else {
        return Ok(());
    };
    let mut index = MediaIndex::default();
    let mut ids = IdGen::new();
    let path = dir.join("testsrc-1080p-10s.mp4");
    let other = dir.join("testsrc-4k-5s.mp4");
    let id = index.import(&prober, &mut ids, &path)?;
    let print = index.entry(id).ok_or("entrée absente")?.fingerprint;
    let refused = index.relink(id, &other);
    match refused {
        Err(Error::FingerprintMismatch {
            id: reported,
            path: reported_path,
            expected,
            found,
        }) => {
            assert_eq!(reported, id);
            assert_eq!(reported_path, other);
            assert_eq!(*expected, print);
            assert_ne!(*found, print);
            assert_eq!(
                found.size,
                fs::metadata(&other)?.len(),
                "l'empreinte trouvée est celle du fichier proposé"
            );
        }
        other => return Err(format!("attendu FingerprintMismatch, obtenu {other:?}").into()),
    }
    let entry = index.entry(id).ok_or("entrée absente")?;
    assert_eq!(entry.path, path, "le chemin n'a pas bougé");
    assert_eq!(entry.fingerprint, print);
    Ok(())
}

#[test]
fn relinking_to_a_missing_file_is_not_found() -> TestResult {
    let Some((prober, dir)) = prober()? else {
        return Ok(());
    };
    let mut index = MediaIndex::default();
    let mut ids = IdGen::new();
    let id = index.import(&prober, &mut ids, &dir.join("sine-440-10s.wav"))?;
    let missing = dir.join("nowhere.wav");
    let refused = index.relink(id, &missing);
    assert!(
        matches!(&refused, Err(Error::NotFound { path }) if *path == missing),
        "{refused:?}"
    );
    Ok(())
}

#[test]
fn media_refs_bridge_the_probed_streams_to_the_timeline() -> TestResult {
    let Some((prober, dir)) = prober()? else {
        return Ok(());
    };
    let mut index = MediaIndex::default();
    let mut ids = IdGen::new();
    let bilingual = index.import(&prober, &mut ids, &dir.join("testsrc-2audio-5s.mp4"))?;
    let sound = index.import(&prober, &mut ids, &dir.join("sine-440-10s.wav"))?;
    let silent = index.import(&prober, &mut ids, &dir.join("testsrc-720p-noaudio-5s.mp4"))?;

    let reference = index.media_ref(bilingual).ok_or("référence absente")?;
    assert_eq!(reference.id, bilingual);
    assert!(reference.has_video);
    assert_eq!(reference.audio_channels, 1, "la première piste AAC, mono");
    assert_eq!(reference.frame_rate, Some(FrameRate::new(25, 1)?));
    assert_eq!(
        reference.duration,
        index
            .entry(bilingual)
            .ok_or("entrée absente")?
            .info
            .duration
    );

    let reference = index.media_ref(sound).ok_or("référence absente")?;
    assert!(!reference.has_video);
    assert_eq!(reference.audio_channels, 1);
    assert_eq!(reference.frame_rate, None);

    let reference = index.media_ref(silent).ok_or("référence absente")?;
    assert!(reference.has_video);
    assert_eq!(reference.audio_channels, 0);
    Ok(())
}

#[test]
fn the_index_round_trips_through_json_and_still_deduplicates() -> TestResult {
    let Some((prober, dir)) = prober()? else {
        return Ok(());
    };
    let mut index = MediaIndex::default();
    let mut ids = IdGen::new();
    let path = dir.join("testsrc-1080p-10s.mp4");
    let video = index.import(&prober, &mut ids, &path)?;
    let sound = index.import(&prober, &mut ids, &dir.join("sine-440-10s.wav"))?;

    let json = serde_json::to_string_pretty(&index)?;
    let mut read: MediaIndex = serde_json::from_str(&json)?;
    assert_eq!(read, index);
    assert_eq!(read.entry(video), index.entry(video));
    assert_eq!(read.media_ref(sound), index.media_ref(sound));
    // Le générateur a voyagé avec le projet : l'index relu reconnaît ce
    // qu'il a déjà, sans lui demander d'identifiant.
    let mut ids: IdGen = serde_json::from_str(&serde_json::to_string(&ids)?)?;
    assert_eq!(read.import(&prober, &mut ids, &path)?, video);
    let next: MediaId = ids.fresh()?;
    assert_eq!(format!("{next:?}"), "MediaId(2)");
    Ok(())
}

#[test]
fn an_exhausted_generator_refuses_the_import_and_leaves_the_index_empty() -> TestResult {
    let Some((prober, dir)) = prober()? else {
        return Ok(());
    };
    let path = dir.join("sine-440-10s.wav");
    // Prochain identifiant : `u64::MAX`, le seul que `fresh` ne peut pas
    // donner sans reboucler.
    let mut ids: IdGen = serde_json::from_str(r#"{"next":18446744073709551615}"#)?;
    let mut index = MediaIndex::default();
    let refused = index.import(&prober, &mut ids, &path);
    assert!(
        matches!(&refused, Err(Error::IdsExhausted { path: reported, .. }) if *reported == path),
        "{refused:?}"
    );
    assert_eq!(index, MediaIndex::default());
    Ok(())
}
