//! Comparer à âge égal (SV-457) : les vues à J+7 lues dans des histoires
//! de relevés écrites par l'épreuve.

use super::engine::{NOW, sample};
use crate::insight::engine::{Maturity, Reading, Sample, study};

/// Un post publié `back` jours avant `NOW`, relevé à `seen` (jours après
/// sa publication, vues), et dont les vues du moment sont les dernières.
fn seen(key: &str, back: i64, seen: &[(f64, f64)]) -> Sample {
    let mut post = sample((key, "tiktok"), back, 0.0, &[]);
    #[expect(
        clippy::cast_possible_truncation,
        reason = "les âges de l'épreuve sont des fractions de jour exactes"
    )]
    let at = |days: f64| post.at + (days * 86_400.0) as i64;
    post.readings = seen
        .iter()
        .map(|(days, views)| Reading {
            at: at(*days),
            views: *views,
        })
        .collect();
    post.views = seen.last().map_or(0.0, |(_, views)| *views);
    post
}

/// Le post `key` après l'analyse de `posts`.
fn aged(posts: Vec<Sample>, key: &str) -> Option<Sample> {
    study(posts, NOW)
        .samples
        .into_iter()
        .find(|s| s.account == key)
}

#[test]
fn views_seen_around_the_seventh_day_are_interpolated_in_log() -> Result<(), String> {
    let post = aged(vec![seen("a", 30, &[(6.0, 1_000.0), (8.0, 2_000.0)])], "a")
        .ok_or("le post manque")?;
    // ln V est une droite en ln t entre les deux relevés.
    let share = (7.0_f64 / 6.0).ln() / (8.0_f64 / 6.0).ln();
    let expected = 1_000.0 * 2.0_f64.powf(share);
    assert_eq!(post.maturity, Maturity::Measured);
    let week = post.week.ok_or("pas de vues à J+7")?;
    assert!((week - expected).abs() < 1e-6, "{week} contre {expected}");
    Ok(())
}

#[test]
fn a_post_younger_than_three_days_is_too_recent_to_compare() -> Result<(), String> {
    let mut posts: Vec<Sample> = (10..20)
        .map(|back| sample(("a", "tiktok"), back, 1_000.0, &[]))
        .collect();
    let mut young = sample(("a", "tiktok"), 0, 50_000.0, &[]);
    young.at = NOW - 71 * 3_600;
    young.key = "jeune".into();
    posts.push(young);
    let study = study(posts, NOW);
    let young = study
        .samples
        .iter()
        .find(|s| s.key == "jeune")
        .ok_or("le post manque")?;
    assert_eq!(young.maturity, Maturity::TooRecent);
    assert_eq!((young.week, young.relative), (None, None));
    Ok(())
}

#[test]
fn a_post_between_three_and_seven_days_is_projected_by_its_recent_slope() -> Result<(), String> {
    // Les vues doublent quand l'âge double : la pente en log vaut 1.
    let post =
        aged(vec![seen("a", 4, &[(2.0, 1_000.0), (4.0, 2_000.0)])], "a").ok_or("le post manque")?;
    assert_eq!(post.maturity, Maturity::Projected);
    let week = post.week.ok_or("pas de vues à J+7")?;
    assert!((week - 2_000.0 * 7.0 / 4.0).abs() < 1e-6, "{week}");
    Ok(())
}

#[test]
fn a_post_first_seen_after_its_seventh_day_keeps_its_views_as_they_are() -> Result<(), String> {
    let post = aged(vec![seen("a", 40, &[(20.0, 3_000.0)])], "a").ok_or("le post manque")?;
    assert_eq!(post.maturity, Maturity::Late);
    let week = post.week.ok_or("pas de vues à J+7")?;
    assert!((week - 3_000.0).abs() < 1e-6, "{week}");
    Ok(())
}

#[test]
fn a_young_post_is_compared_to_older_ones_at_the_same_age() -> Result<(), String> {
    // Les anciens posts ont fait 1 000 vues à J+7, puis 3 000 à J+60.
    let mut posts: Vec<Sample> = (0..10)
        .map(|rank| {
            let mut post = seen("a", 70 + rank, &[(7.0, 1_000.0), (60.0, 3_000.0)]);
            post.key = format!("ancien-{rank}");
            post
        })
        .collect();
    let mut young = seen("a", 7, &[(7.0, 1_000.0)]);
    young.key = "jeune".into();
    posts.push(young);
    let study = study(posts, NOW);
    let young = study
        .samples
        .iter()
        .find(|s| s.key == "jeune")
        .ok_or("le post manque")?;
    let relative = young.relative.ok_or("pas de performance relative")?;
    assert!(
        (relative - 1.0).abs() < 1e-9,
        "à sept jours, il fait l'ordinaire du compte, pas ×0,33 : {relative}"
    );
    Ok(())
}
