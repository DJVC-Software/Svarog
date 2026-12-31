//! L'usure d'un format (SV-461), sur des séries simulées semées : une
//! usure retrouvée, aucune sans usure, et le post de lancement laissé de
//! côté.

use super::engine::{NOW, sample};
use super::fdr::Draw;
use crate::insight::engine::{Factor, Sample, Wear, study};

const DRAWS: u64 = 100;
const WORN: &str = "avant-apres";

/// 120 posts d'un compte, un par jour ; le format « avant-après » par
/// blocs de 10 jours tous les 40 jours, chaque répétition rapprochée
/// multipliant ses vues par `decay`.
fn posts(seed: u64, decay: f64) -> Vec<Sample> {
    let mut draw = Draw(seed);
    (0..120_i64)
        .map(|place| {
            let rank = place % 40;
            let format = if rank < 10 {
                WORN
            } else {
                draw.pick(&["vlog", "tuto"])
            };
            let worn = if format == WORN {
                decay.powi(i32::try_from(rank).unwrap_or_default())
            } else {
                1.0
            };
            let views = 1_000.0 * worn * (0.5 * draw.normal()).exp();
            sample(
                ("a", "tiktok"),
                128 - place,
                views,
                &[(Factor::Format, format)],
            )
        })
        .collect()
}

fn worn(wear: &[Wear]) -> Option<&Wear> {
    wear.iter()
        .find(|wear| wear.found.level == WORN && wear.holds)
}

#[test]
fn a_format_repeated_closely_is_found_to_wear_with_its_true_cost() {
    // Chaque répétition rapprochée coûte 15 % : ×0,85.
    let mut effects: Vec<f64> = (0..DRAWS)
        .filter_map(|draw| {
            let study = study(posts(0xe0 + draw, 0.85), NOW);
            worn(&study.wear).map(|wear| wear.ratio.effect)
        })
        .collect();
    effects.sort_by(f64::total_cmp);
    let median = effects.get(effects.len() / 2).copied().unwrap_or_default();
    assert!(effects.len() >= 90, "{} tirages sur {DRAWS}", effects.len());
    assert!((median - 0.85).abs() < 0.03, "effet médian ×{median}");
}

#[test]
fn a_format_that_does_not_wear_gives_no_finding_in_nine_draws_out_of_ten() {
    let alarms = (0..DRAWS)
        .filter(|draw| {
            let study = study(posts(0xf0 + draw, 1.0), NOW);
            study.wear.iter().any(|wear| wear.holds)
        })
        .count();
    assert!(
        alarms <= 10,
        "{alarms} tirages sur {DRAWS} disent une usure"
    );
}

#[test]
fn the_post_that_launched_a_format_is_left_out_of_its_wear() {
    // Le format arrive au 40e jour : son premier post fait dix fois
    // l'ordinaire, les suivants l'ordinaire. Sans lui, rien ne s'use, ni
    // ne pourrait s'user.
    let posts: Vec<Sample> = (0..90_i64)
        .map(|place| {
            let launched = place >= 40 && place % 2 == 0;
            let format = if launched { WORN } else { "vlog" };
            let wobble = 1.0 + 0.01 * f64::from(i32::try_from(place % 5).unwrap_or_default());
            let views = if place == 40 {
                10_000.0
            } else {
                1_000.0 * wobble
            };
            sample(
                ("a", "tiktok"),
                98 - place,
                views,
                &[(Factor::Format, format)],
            )
        })
        .collect();
    let study = study(posts, NOW);
    let worn = study.wear.iter().find(|wear| wear.found.level == WORN);
    assert!(worn.is_none(), "{worn:?}");
}
