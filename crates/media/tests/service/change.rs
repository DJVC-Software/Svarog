//! Après l'import : retirer un média que rien ne nomme et refuser un
//! média référencé, relier une entrée à une copie sondée et refuser un
//! autre contenu, lire l'image sur le proxy — refait quand le cache l'a
//! évincé.

use std::fs;

use svarog_media::{Error, FrameSize};
use svarog_timeline::Timecode;

use crate::{Setup, TestResult, bench, bench_with, fixtures_dir};

#[test]
fn removing_an_unreferenced_media_forgets_it_and_a_referenced_one_is_refused() -> TestResult {
    let Some(mut bench) = bench("remove")? else {
        return Ok(());
    };
    let [ultra_hd, sine, small] = bench.import_three()?;
    let referenced = [ultra_hd.id, small.id];
    let removed = bench.service.remove(sine.id, &referenced)?;
    assert_eq!(removed.path, fixtures_dir().join("sine-440-10s.wav"));
    assert_eq!(bench.service.list().len(), 2);
    assert!(matches!(
        bench.service.info(sine.id),
        Err(Error::UnknownMedia { id }) if id == sine.id
    ));
    match bench.service.remove(ultra_hd.id, &referenced) {
        Err(Error::Referenced { id, path }) => {
            assert_eq!(id, ultra_hd.id);
            assert_eq!(path, fixtures_dir().join("testsrc-4k-5s.mp4"));
        }
        other => return Err(format!("attendu Referenced, obtenu {other:?}").into()),
    }
    assert_eq!(bench.service.list().len(), 2, "rien n'a bougé");
    let proxy = bench
        .service
        .info(ultra_hd.id)?
        .proxy
        .clone()
        .ok_or("proxy absent")?;
    assert!(proxy.is_file(), "le proxy reste dans le cache");
    bench.cleanup()?;
    Ok(())
}

#[test]
fn relink_accepts_a_copy_after_probing_it_and_refuses_another_content() -> TestResult {
    let Some(mut bench) = bench("relink")? else {
        return Ok(());
    };
    let sine = bench.import("sine-440-10s.wav")?;
    let copy = bench.copy("sine-440-10s.wav", "deplace.wav")?;
    bench.service.relink(sine.id, &copy)?;
    assert_eq!(bench.service.info(sine.id)?.path, copy);
    let other = fixtures_dir().join("testsrc-720p-noaudio-5s.mp4");
    match bench.service.relink(sine.id, &other) {
        Err(Error::FingerprintMismatch { id, path, .. }) => {
            assert_eq!(id, sine.id);
            assert_eq!(path, other);
        }
        other => return Err(format!("attendu FingerprintMismatch, obtenu {other:?}").into()),
    }
    assert_eq!(bench.service.info(sine.id)?.path, copy, "rien n'a bougé");
    bench.cleanup()?;
    Ok(())
}

#[test]
fn a_frame_is_read_on_the_proxy_and_the_source_only_for_native_size() -> TestResult {
    let Some(mut bench) = bench("frame")? else {
        return Ok(());
    };
    // Une copie que le test peut effacer : si l'image vient encore, elle
    // vient du proxy.
    let copy = bench.copy("testsrc-4k-5s.mp4", "source.mp4")?;
    let report = bench.service.import(&mut bench.ids, &copy)?;
    assert!(report.proxy_scheduled);
    fs::remove_file(&copy)?;
    let t = Timecode::new(1, 1)?;
    let frame = bench.service.frame_at(report.id, t, FrameSize::Proxy)?;
    assert_eq!((frame.width, frame.height), (960, 540));
    match bench.service.frame_at(report.id, t, FrameSize::Native) {
        Err(Error::NotFound { path }) => assert_eq!(path, copy),
        other => return Err(format!("attendu NotFound, obtenu {other:?}").into()),
    }
    bench.cleanup()?;
    Ok(())
}

#[test]
fn a_frame_is_read_on_the_proxy_again_after_the_cache_evicted_it() -> TestResult {
    // Un plafond nul, sans vignette : chaque proxy produit évince le
    // précédent, et rien d'autre n'entre dans le cache.
    let setup = Setup {
        max_bytes: 0,
        thumbnails: false,
    };
    let Some(mut bench) = bench_with("evicted", setup)? else {
        return Ok(());
    };
    let ultra_hd = bench.import("testsrc-4k-5s.mp4")?;
    let proxy = bench
        .service
        .info(ultra_hd.id)?
        .proxy
        .clone()
        .ok_or("proxy absent")?;
    assert!(proxy.is_file(), "produit à l'import");
    let full_hd = bench.import("testsrc-1080p-10s.mp4")?;
    assert!(full_hd.proxy_scheduled, "1 080 lignes : plus de 720");
    assert!(!proxy.is_file(), "évincé par le proxy de la 1080p");
    let t = Timecode::new(1, 1)?;
    let frame = bench.service.frame_at(ultra_hd.id, t, FrameSize::Proxy)?;
    assert_eq!((frame.width, frame.height), (960, 540));
    assert!(proxy.is_file(), "refait par le cache, au même chemin");
    assert_eq!(
        bench.service.info(ultra_hd.id)?.proxy.as_deref(),
        Some(proxy.as_path()),
        "l'entrée n'a pas bougé"
    );
    bench.cleanup()?;
    Ok(())
}
