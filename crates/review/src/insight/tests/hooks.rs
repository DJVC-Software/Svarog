//! La part restée après l'accroche (SV-460), croisée avec l'accroche et
//! l'ouverture du montage, sur des exports CSV écrits par l'épreuve : un
//! effet connu se retrouve avec son signe, des données sans effet n'en
//! donnent pas.

use super::fdr::Draw;
use super::retention::{Row, analysed};
use crate::insight::engine::{Factor, Study};
use crate::insight::project::Video;
use crate::insight::watch::{Signal, hook_measure, offered};

type TestResult = Result<(), Box<dyn std::error::Error>>;

/// Les écarts retenus de `factor` au niveau `level`, tous réseaux.
fn kept(study: &Study, factor: Factor, level: &str) -> Vec<f64> {
    study
        .hooks
        .kept
        .iter()
        .filter(|f| f.scope.network.is_none() && f.found.factor == factor && f.found.level == level)
        .map(|f| f.ratio.effect)
        .collect()
}

/// 60 Reels, une accroche sur deux est une question : son taux de saut
/// est de 35 % contre 50 % (65 restés contre 50, ×1,3), bruit de 6 points.
fn questions(draw: &mut Draw) -> Vec<Row> {
    (0..60)
        .map(|rank| {
            let asked = rank % 2 == 0;
            let skip: f64 = if asked { 35.0 } else { 50.0 } + 6.0 * draw.normal();
            Row {
                hook: Some(if asked { "question" } else { "pov" }),
                cells: format!("{skip:.1} %"),
                ..Row::default()
            }
        })
        .collect()
}

#[test]
fn a_question_hook_that_holds_viewers_is_found_with_its_sign() -> TestResult {
    let mut found = 0;
    for seed in 1..=10 {
        let study = analysed("instagram", "Skip rate", &questions(&mut Draw(seed)))?;
        let asked = kept(&study, Factor::Hook, "question");
        assert!(
            asked.iter().all(|effect| *effect > 1.0),
            "graine {seed} : {asked:?}"
        );
        assert!(kept(&study, Factor::Hook, "pov").iter().all(|e| *e < 1.0));
        found += usize::from(!asked.is_empty());
    }
    assert!(found >= 9, "retrouvée dans {found} tirages sur 10");
    Ok(())
}

/// 60 Shorts publiés depuis Svarog, un sur trois coupe avant 3 s : 82 %
/// choisissent de le regarder, contre 64 %, bruit de 5 points.
fn cuts(draw: &mut Draw) -> Vec<Row> {
    (0..60)
        .map(|rank| {
            let cut = rank % 3 == 0;
            let chose: f64 = if cut { 82.0 } else { 64.0 } + 5.0 * draw.normal();
            Row {
                video: Some(Video {
                    seconds: 30.0,
                    opening_cut: Some(cut),
                    ..Video::default()
                }),
                cells: format!("{chose:.1}"),
                ..Row::default()
            }
        })
        .collect()
}

#[test]
fn a_cut_before_three_seconds_that_holds_viewers_is_found_with_its_sign() -> TestResult {
    let mut found = 0;
    for seed in 1..=10 {
        let study = analysed("youtube", "Stayed to watch (%)", &cuts(&mut Draw(seed)))?;
        let with = kept(&study, Factor::OpeningCut, "avec");
        assert!(
            with.iter().all(|effect| *effect > 1.0),
            "graine {seed} : {with:?}"
        );
        found += usize::from(!with.is_empty());
    }
    assert!(found >= 9, "retrouvée dans {found} tirages sur 10");
    Ok(())
}

/// 60 Reels dont le taux de saut ne dépend de rien : accroche et texte
/// d'ouverture tirés à part, saut de 45 % à 8 points près.
fn nothing(draw: &mut Draw) -> Vec<Row> {
    (0..60)
        .map(|_| {
            let hook = draw.pick(&["question", "pov", "chiffre"]);
            let text = draw.pick(&["", "Regarde ça"]);
            let skip: f64 = 45.0 + 8.0 * draw.normal();
            Row {
                hook: Some(hook),
                video: Some(Video {
                    seconds: 20.0,
                    opening: text.into(),
                    ..Video::default()
                }),
                cells: format!("{skip:.1} %"),
            }
        })
        .collect()
}

#[test]
fn without_any_effect_no_hook_difference_is_kept() -> TestResult {
    let mut fooled = 0;
    for seed in 1..=40 {
        let study = analysed("instagram", "Skip rate", &nothing(&mut Draw(seed)))?;
        assert!(study.hooks.tested > 0, "les écarts sont testés");
        fooled += usize::from(!study.hooks.kept.is_empty());
    }
    assert!(fooled <= 4, "{fooled} tirages sur 40 gardent un faux écart");
    Ok(())
}

#[test]
fn each_network_says_which_hook_measure_it_offers() {
    assert!(hook_measure("youtube").is_some());
    assert!(hook_measure("instagram").is_some());
    assert_eq!(
        hook_measure("tiktok"),
        None,
        "ses exports connus n'en ont pas"
    );
    assert!(offered("instagram").contains(&Signal::Skip));
}
