//! Le tableau : totaux, score, tendance et ordre, repris des épreuves de
//! l'accueil du site.

use super::{account, post, survey};
use crate::buffer::board::{Period, compute};
use crate::buffer::harvest::Harvest;
use crate::buffer::port::BufferError;
use crate::buffer::survey::{Failure, Survey};

/// L'heure de la relève des épreuves.
const NOW: i64 = 1_800_000_000;
const DAY: i64 = 86_400;

/// Le score de la ligne `id`.
fn score_of(board: &crate::buffer::Board, id: &str) -> Option<f64> {
    let line = board.lines.iter().find(|line| line.account.id == id);
    line.map(|line| line.score)
}

#[test]
fn the_score_is_measured_against_the_median_of_its_network() {
    let accounts = vec![
        account("tt-a", "tiktok"),
        account("tt-b", "tiktok"),
        account("ig", "instagram"),
    ];
    let posts = vec![
        post("tt-a", NOW - DAY, 10_000.0, 1_000.0),
        post("tt-b", NOW - DAY, 1_000.0, 50.0),
        post("ig", NOW - DAY, 100.0, 10.0),
    ];
    let board = compute(&survey(NOW, accounts, posts), Period::Week);
    assert_eq!(
        score_of(&board, "ig"),
        Some(100.0),
        "seul de son réseau : médian"
    );
    assert_eq!(board.lines[0].account.id, "tt-a");
    // Médiane de deux : le milieu. Vues 10 000 contre 5 500, engagement
    // 10 % contre 7,5 %.
    let expected = 50.0 * (10_000.0 / 5_500.0 + 10.0 / 7.5);
    let score = score_of(&board, "tt-a").unwrap_or_default();
    assert!((score - expected).abs() < 1e-9, "{score} contre {expected}");
}

#[test]
fn accounts_without_posts_then_disconnected_ones_close_the_ranking() {
    let mut gone = account("gone", "tiktok");
    gone.disconnected = true;
    let accounts = vec![gone, account("idle", "tiktok"), account("busy", "tiktok")];
    let posts = vec![
        post("busy", NOW - DAY, 1.0, 0.0),
        post("gone", NOW - DAY, 1e6, 0.0),
    ];
    let board = compute(&survey(NOW, accounts, posts), Period::Week);
    let ids: Vec<&str> = board
        .lines
        .iter()
        .map(|line| line.account.id.as_str())
        .collect();
    assert_eq!(ids, ["busy", "idle", "gone"]);
}

#[test]
fn the_trend_compares_views_per_post_with_the_period_before() {
    let posts = vec![
        post("a", NOW - DAY, 200.0, 0.0),
        post("a", NOW - 9 * DAY, 100.0, 0.0),
        post("a", NOW - 10 * DAY, 100.0, 0.0),
        // Hors des deux semaines : ni dans l'une, ni dans l'autre.
        post("a", NOW - 20 * DAY, 9_000.0, 0.0),
    ];
    let board = compute(
        &survey(NOW, vec![account("a", "tiktok")], posts),
        Period::Week,
    );
    assert_eq!(board.lines[0].trend, Some(100.0));
    assert_eq!(board.lines[0].harvest.posts, 1);
}

#[test]
fn an_account_without_posts_before_has_no_trend() {
    let posts = vec![post("a", NOW - DAY, 200.0, 0.0)];
    let board = compute(
        &survey(NOW, vec![account("a", "tiktok")], posts),
        Period::Week,
    );
    assert_eq!(board.lines[0].trend, None);
}

#[test]
fn the_totals_add_every_account_over_the_period_only() {
    let accounts = vec![account("a", "tiktok"), account("b", "instagram")];
    let posts = vec![
        post("a", NOW - DAY, 100.0, 10.0),
        post("b", NOW - 2 * DAY, 300.0, 20.0),
        post("b", NOW - 20 * DAY, 1_000.0, 70.0),
    ];
    let survey = survey(NOW, accounts, posts);
    let week = compute(&survey, Period::Week).total;
    assert_eq!((week.posts, week.views, week.reactions), (2, 400.0, 30.0));
    assert!((week.engagement() - 7.5).abs() < 1e-9);
    let month = compute(&survey, Period::Month).total;
    assert_eq!((month.posts, month.views), (3, 1_400.0));
}

#[test]
fn views_fall_back_to_impressions_and_reactions_to_likes() {
    let counts = |pairs: &[(&str, f64)]| -> Vec<(String, f64)> {
        pairs
            .iter()
            .map(|(name, value)| ((*name).to_owned(), *value))
            .collect()
    };
    let harvest = Harvest::of_post(&counts(&[
        ("impressions", 40.0),
        ("reach", 30.0),
        ("likes", 4.0),
        ("shares", 1.0),
        ("reposts", 2.0),
    ]));
    assert_eq!(
        (harvest.views, harvest.reactions, harvest.shares),
        (40.0, 4.0, 3.0)
    );
    let harvest = Harvest::of_post(&counts(&[("views", 10.0), ("impressions", 40.0)]));
    assert!((harvest.views - 10.0).abs() < 1e-9);
}

#[test]
fn a_survey_of_failures_only_keeps_the_last_known_figures() {
    let before = survey(NOW - DAY, vec![account("a", "tiktok")], Vec::new());
    let failed = Survey {
        failures: vec![Failure {
            connector: crate::connector::BUFFER.into(),
            key: 0,
            error: BufferError::KeyRefused.into(),
        }],
        at: NOW,
        ..Survey::default()
    };
    let kept = failed.over(Some(before));
    assert_eq!(kept.at, NOW - DAY, "l'heure des chiffres reste la leur");
    assert_eq!(kept.accounts.len(), 1);
    assert_eq!(
        kept.failures[0].to_string(),
        "clé 1 : clé refusée par Buffer"
    );
}
