//! Importer : trois médias listés dans l'ordre, le proxy et la vignette
//! là où la politique les demande, un même contenu importé trois fois
//! sous un seul identifiant, un import qui échoue nommé avec sa cause.

use std::fs;

use svarog_media::Error;
use svarog_timeline::MediaId;

use crate::{TestResult, bench, fixtures_dir, probe};

#[test]
fn three_imports_are_listed_in_order_with_a_proxy_and_a_thumbnail_where_the_policy_says()
-> TestResult {
    let Some(mut bench) = bench("three")? else {
        return Ok(());
    };
    let [ultra_hd, sine, small] = bench.import_three()?;
    assert!(
        ultra_hd.proxy_scheduled,
        "3 840 × 2 160 : plus de 720 lignes"
    );
    assert!(!sine.proxy_scheduled, "sans image");
    assert!(!small.proxy_scheduled, "720 lignes : pas plus de 720");
    let listed: Vec<MediaId> = bench.service.list().map(|(id, _)| id).collect();
    assert_eq!(listed, [ultra_hd.id, sine.id, small.id]);
    assert_eq!(bench.service.info(sine.id)?.info, sine.info);
    let proxy = bench
        .service
        .info(ultra_hd.id)?
        .proxy
        .clone()
        .ok_or("proxy demandé mais absent de l'entrée")?;
    assert!(proxy.starts_with(bench.cache_dir()), "{}", proxy.display());
    assert_eq!(probe(&proxy)?, "h264,960,540");
    assert_eq!(bench.service.info(sine.id)?.proxy, None);
    assert_eq!(bench.service.info(small.id)?.proxy, None);
    // Une vignette par média qui a une image, sous son empreinte ; rien
    // sous celle du sinus, qui n'a rien à produire.
    assert_eq!(bench.thumbnails_of(ultra_hd.id)?, 1);
    assert_eq!(bench.thumbnails_of(small.id)?, 1);
    let print = bench.service.info(sine.id)?.fingerprint.to_string();
    assert!(!bench.cache_dir().join(print).exists());
    bench.cleanup()?;
    Ok(())
}

#[test]
fn importing_the_same_content_twice_keeps_the_identifier_the_proxy_and_the_generator() -> TestResult
{
    let Some(mut bench) = bench("twice")? else {
        return Ok(());
    };
    let first = bench.import("testsrc-4k-5s.mp4")?;
    let proxy = bench
        .service
        .info(first.id)?
        .proxy
        .clone()
        .ok_or("proxy absent")?;
    let written = fs::metadata(&proxy)?.modified()?;
    // Le même fichier, puis une copie ailleurs : même contenu, même média.
    let again = bench.import("testsrc-4k-5s.mp4")?;
    assert_eq!(again, first);
    let copy = bench.copy("testsrc-4k-5s.mp4", "copie.mp4")?;
    let moved = bench.service.import(&mut bench.ids, &copy)?;
    assert_eq!(moved, first, "le rapport est le même, proxy compris");
    assert_eq!(
        bench.service.info(first.id)?.path,
        copy,
        "le chemin est le dernier vu"
    );
    assert_eq!(bench.service.list().len(), 1);
    assert_eq!(
        fs::metadata(&proxy)?.modified()?,
        written,
        "le proxy n'a pas été réécrit"
    );
    // Trois imports, un seul identifiant consommé : le suivant est le 1.
    let next: MediaId = bench.ids.fresh()?;
    assert_eq!(format!("{next:?}"), "MediaId(1)");
    bench.cleanup()?;
    Ok(())
}

#[test]
fn an_import_that_fails_names_the_media_and_the_cause() -> TestResult {
    let Some(mut bench) = bench("failed")? else {
        return Ok(());
    };
    let missing = fixtures_dir().join("absent.mp4");
    match bench.service.import(&mut bench.ids, &missing) {
        Err(Error::Import { path, source }) => {
            assert_eq!(path, missing);
            assert!(matches!(*source, Error::NotFound { .. }), "{source}");
        }
        other => return Err(format!("attendu Import, obtenu {other:?}").into()),
    }
    let corrupt = fixtures_dir().join("corrupt.mp4");
    match bench.service.import(&mut bench.ids, &corrupt) {
        Err(Error::Import { path, source }) => {
            assert_eq!(path, corrupt);
            assert!(matches!(*source, Error::Unreadable { .. }), "{source}");
        }
        other => return Err(format!("attendu Import, obtenu {other:?}").into()),
    }
    assert_eq!(bench.service.list().len(), 0);
    bench.cleanup()?;
    Ok(())
}
