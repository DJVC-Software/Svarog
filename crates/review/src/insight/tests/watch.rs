//! Ce que les exports ajoutent aux posts (SV-440) : gardé dans l'archive,
//! complété d'un export à l'autre, comparé par le moteur comme les autres
//! facteurs, sans jamais en tirer de suggestion.

use super::engine::{NOW, sample};
use crate::buffer::tests::{account, post, survey};
use crate::insight::Archive;
use crate::insight::catalog::Catalog;
use crate::insight::engine::{Factor, Sample, study};
use crate::insight::traits::samples;
use crate::insight::watch::{Signal, Watch, offered};

type TestResult = Result<(), Box<dyn std::error::Error>>;

#[test]
fn a_newer_export_replaces_what_it_says_and_keeps_the_rest() {
    let mut watch = Watch {
        seconds: Some(10.0),
        percent: Some(40.0),
        ..Watch::default()
    };
    watch.merge(Watch {
        seconds: Some(12.0),
        sources: vec![("Pour toi".into(), 80.0)],
        ..Watch::default()
    });
    assert_eq!(watch.seconds, Some(12.0));
    assert_eq!(watch.percent, Some(40.0));
    assert_eq!(watch.main_source(), Some("Pour toi"));
}

#[test]
fn imported_signals_become_levels_of_the_post() -> TestResult {
    let mut one = post("tt", NOW, 2_000.0, 1.0);
    one.sheet.id = "p-1".into();
    let mut archive = Archive::default();
    archive.record(&survey(NOW + 3_600, Vec::new(), vec![one]));
    let watch = Watch {
        seconds: Some(12.0),
        percent: Some(104.0),
        followers: Some(4.0),
        sources: vec![("Recherche".into(), 60.0), ("Pour toi".into(), 30.0)],
        ..Watch::default()
    };
    archive.watched(vec![("p-1".into(), watch)]);
    let found = samples(&archive, &[account("tt", "tiktok")], &Catalog::shipped()?);
    let sample = found.first().ok_or("aucun post")?;
    assert_eq!(sample.level(Factor::WatchTime), Some("10 à 20 s"));
    assert_eq!(
        sample.level(Factor::Retention),
        Some("100 % et plus (boucle)")
    );
    assert_eq!(
        sample.level(Factor::Followers),
        Some("1 à 5 pour 1 000 vues")
    );
    assert_eq!(sample.level(Factor::Source), Some("Recherche"));
    assert!(!sample.knows(Factor::Chose), "l'export ne le disait pas");
    Ok(())
}

#[test]
fn imports_survive_the_cache_and_leave_with_their_post() -> TestResult {
    let mut one = post("tt", NOW, 100.0, 1.0);
    one.sheet.id = "p-1".into();
    let mut archive = Archive::default();
    archive.record(&survey(NOW + 3_600, Vec::new(), vec![one]));
    archive.watched(vec![(
        "p-1".into(),
        Watch {
            seconds: Some(9.0),
            ..Watch::default()
        },
    )]);
    let read: Archive = serde_json::from_str(&serde_json::to_string(&archive)?)?;
    assert_eq!(read.watch.get("p-1").and_then(|w| w.seconds), Some(9.0));
    let mut later = read;
    later.record(&survey(NOW + 100 * 86_400, Vec::new(), Vec::new()));
    assert!(
        later.watch.is_empty(),
        "un post oublié emporte ses statistiques"
    );
    Ok(())
}

/// Quarante posts : ceux vus à plus de 80 % font trois fois les vues.
fn retained() -> Vec<Sample> {
    (0..40)
        .map(|back| {
            let held = back % 2 == 0;
            let views = if held { 3_000.0 } else { 1_000.0 }
                * (1.0 + 0.05 * f64::from(u8::try_from(back % 3).unwrap_or_default()));
            let level = if held { "80 à 100 %" } else { "30 à 50 %" };
            sample(("a", "youtube"), back, views, &[(Factor::Retention, level)])
        })
        .collect()
}

#[test]
fn the_engine_compares_retention_like_any_factor_but_advises_nothing_from_it() {
    let study = study(retained(), NOW);
    let found = study
        .findings
        .iter()
        .find(|f| f.found.factor == Factor::Retention && f.found.level == "80 à 100 %");
    assert!(
        found.is_some_and(|f| f.ratio.effect > 1.0),
        "{:?}",
        study.findings
    );
    assert!(
        study
            .advice
            .iter()
            .all(|a| !a.finding.found.factor.outcome()),
        "une rétention se constate, elle ne se conseille pas"
    );
}

#[test]
fn a_network_without_export_offers_no_signal() {
    assert!(offered("linkedin").is_empty());
    assert!(offered("youtube").contains(&Signal::Chose));
    assert!(!offered("instagram").contains(&Signal::Chose));
}
