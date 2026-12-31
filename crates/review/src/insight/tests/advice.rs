//! Les suggestions : seulement depuis des effets démêlés retenus, une par
//! facteur et par découpage, et jamais « ne publie pas à telle heure ».

use super::engine::{NOW, questions, sample};
use crate::insight::engine::{Factor, Move, Sample, study};

#[test]
fn suggestions_come_only_from_retained_findings() {
    let study = study(questions("tiktok", "a", 1_000.0), NOW);
    assert!(!study.advice.is_empty());
    assert!(
        study
            .advice
            .iter()
            .all(|a| study.model.effects.contains(&a.finding))
    );
    let more = study
        .advice
        .iter()
        .find(|a| a.finding.found.level == "question");
    assert_eq!(more.map(|a| a.act), Some(Move::More));
    let quiet = study_without_data();
    assert!(quiet.advice.is_empty() && quiet.model.effects.is_empty());
}

fn study_without_data() -> crate::insight::engine::Study {
    study(
        (0..4)
            .map(|back| sample(("a", "tiktok"), back, 10.0, &[]))
            .collect(),
        NOW,
    )
}

#[test]
fn a_timing_finding_says_when_and_never_when_not() {
    let posts: Vec<Sample> = (0..40)
        .map(|back| {
            let evening = back % 2 == 0;
            let band = if evening { "18–21 h" } else { "9–12 h" };
            sample(
                ("a", "tiktok"),
                back,
                if evening { 3_000.0 } else { 1_000.0 },
                &[(Factor::Hour, band)],
            )
        })
        .collect();
    let study = study(posts, NOW);
    let hours: Vec<Move> = study
        .advice
        .iter()
        .filter(|a| a.finding.found.factor == Factor::Hour)
        .map(|a| a.act)
        .collect();
    assert_eq!(hours, [Move::When], "le soir, et pas « moins le matin »");
}

#[test]
fn a_word_of_the_text_is_never_advised() {
    let posts: Vec<Sample> = (0..40)
        .map(|back| {
            let word = if back % 2 == 0 { "recette" } else { "astuce" };
            let views = if back % 2 == 0 { 3_000.0 } else { 1_000.0 };
            sample(("a", "tiktok"), back, views, &[(Factor::Word, word)])
        })
        .collect();
    let study = study(posts, NOW);
    assert!(!study.findings.is_empty(), "le constat existe");
    assert!(study.advice.is_empty(), "mais ne devient pas un conseil");
}
