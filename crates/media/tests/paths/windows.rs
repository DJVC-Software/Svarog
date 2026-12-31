//! Ce que seul Windows a : le préfixe `\\?\` que `fs::canonicalize` rend,
//! un chemin au-delà de `MAX_PATH` (260 unités UTF-16), des séparateurs
//! `/` dans un chemin absolu, et un nom de fichier qui n'est pas de
//! l'Unicode — un substitut UTF-16 non apparié, que NTFS accepte.
//!
//! Les trois premiers passent : ffmpeg ouvre par `CreateFileW` et, depuis
//! 4.4, préfixe lui-même `\\?\` un chemin trop long (`get_extended_win32_path`),
//! côté lecture comme côté écriture. Le quatrième est refusé, et c'est ce
//! que le test fixe : ffmpeg reçoit ses arguments en UTF-8, un substitut
//! non apparié y devient U+FFFD et le fichier n'est plus trouvé — l'erreur
//! est typée, nomme le chemin, et rien ne panique. Le pendant Unix — des
//! octets qui ne sont pas de l'UTF-8 — n'est pas testable ici ; macOS le
//! refuse à la création (APFS), Linux l'accepterait.

use std::ffi::OsString;
use std::fs;
use std::os::windows::ffi::{OsStrExt, OsStringExt};
use std::path::PathBuf;
use std::time::Duration;

use svarog_media::{Error, FfprobeProber, FrameSize, Prober};
use svarog_timeline::Timecode;

use crate::{Bench, DIR, FIXTURE, TestResult, fixtures_dir, probe_video, temp_dir};

/// Limite historique de Win32, en unités UTF-16, prefixe et nul compris.
const MAX_PATH: usize = 260;

#[test]
fn a_verbatim_path_is_imported_as_given_and_decoded_from_its_proxy() -> TestResult {
    let Some(mut bench) = Bench::new("verbatim")? else {
        return Ok(());
    };
    let verbatim = fs::canonicalize(&bench.source)?;
    assert!(
        verbatim
            .as_os_str()
            .encode_wide()
            .take(4)
            .eq(r"\\?\".encode_utf16()),
        "{} sans préfixe verbatim",
        verbatim.display()
    );
    let report = bench.import(&verbatim)?;
    assert_eq!(bench.service.info(report.id)?.path, verbatim);
    let proxy = bench
        .service
        .info(report.id)?
        .proxy
        .clone()
        .ok_or("proxy absent")?;
    assert!(proxy.starts_with(bench.cache_dir()), "{}", proxy.display());
    let frame = bench
        .service
        .frame_at(report.id, Timecode::new(5, 1)?, FrameSize::Proxy)?;
    assert_eq!((frame.width, frame.height), (960, 540));
    bench.cleanup()?;
    Ok(())
}

#[test]
fn forward_slashes_are_accepted_and_kept_as_given() -> TestResult {
    let Some(mut bench) = Bench::new("slashes")? else {
        return Ok(());
    };
    let slashed = PathBuf::from(
        bench
            .source
            .to_str()
            .ok_or("chemin non UTF-8")?
            .replace('\\', "/"),
    );
    // Deux `Path` égaux composant par composant — `/` et `\` sont tous
    // deux séparateurs pour `std` — mais pas octet par octet : c'est la
    // forme en `/` que ffmpeg reçoit, et que l'entrée garde.
    assert_eq!(slashed, bench.source);
    assert_ne!(slashed.as_os_str(), bench.source.as_os_str());
    let report = bench.import(&slashed)?;
    assert_eq!(
        bench.service.info(report.id)?.path.as_os_str(),
        slashed.as_os_str()
    );
    let frame = bench
        .service
        .frame_at(report.id, Timecode::new(5, 1)?, FrameSize::Native)?;
    assert_eq!((frame.width, frame.height), (1920, 1080));
    bench.cleanup()?;
    Ok(())
}

#[test]
fn a_path_beyond_max_path_is_imported_with_its_proxy_and_decoded() -> TestResult {
    // Deux composants de 130 lettres accentuées : sous les 255 d'un nom,
    // au-delà des 260 du chemin entier quel que soit le dossier temporaire.
    let base = temp_dir("long")?;
    let root = base.join("é".repeat(130)).join("ü".repeat(130));
    let Some(mut bench) = Bench::at(root)? else {
        return Ok(());
    };
    let source = bench.source.clone();
    let units = source.as_os_str().encode_wide().count();
    assert!(units > MAX_PATH, "{units} unités : pas au-delà de MAX_PATH");
    let report = bench.import(&source)?;
    let proxy = bench
        .service
        .info(report.id)?
        .proxy
        .clone()
        .ok_or("proxy absent")?;
    assert!(proxy.as_os_str().encode_wide().count() > MAX_PATH);
    assert!(proxy.is_file(), "{} absent", proxy.display());
    assert_eq!(probe_video(&proxy)?, "h264,960,540");
    let frame = bench
        .service
        .frame_at(report.id, Timecode::new(5, 1)?, FrameSize::Proxy)?;
    assert_eq!((frame.width, frame.height), (960, 540));
    // La racine du banc est au fond de `base` : les deux composants longs
    // partent avec elle, ce que `cleanup` seul ne ferait pas.
    bench.cleanup()?;
    fs::remove_dir_all(base)?;
    Ok(())
}

#[test]
fn a_name_that_is_not_unicode_is_refused_as_unreadable_and_names_the_path() -> TestResult {
    let Some(bench) = Bench::new("surrogate")? else {
        return Ok(());
    };
    // `vid` + U+D800 seul + `éo.mp4` : NTFS l'écrit, aucun UTF-8 ne le dit.
    let mut units: Vec<u16> = "vid".encode_utf16().collect();
    units.push(0xD800);
    units.extend("éo.mp4".encode_utf16());
    let path = bench.root.join(DIR).join(OsString::from_wide(&units));
    assert!(path.to_str().is_none(), "le nom se lit en UTF-8");
    fs::copy(fixtures_dir().join(FIXTURE), &path)?;
    let prober = FfprobeProber::new(PathBuf::from("ffprobe"), Duration::from_secs(30));
    match prober.probe(&path) {
        Err(Error::Unreadable { path: reported, .. }) => assert_eq!(reported, path),
        other => return Err(format!("attendu Unreadable, obtenu {other:?}").into()),
    }
    bench.cleanup()?;
    Ok(())
}
