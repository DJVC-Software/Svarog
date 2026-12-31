//! Les chiffres jour par jour des graphiques (SV-425) : les jours civils de
//! Paris, un jour sans post à zéro, les bornes de la période, et les posts
//! les plus vus.

use super::{account, post, survey};
use crate::buffer::board::Period;
use crate::buffer::daily::{best, daily, sum};
use crate::buffer::harvest::Harvest;
use crate::buffer::paris::parse;

/// L'heure de la relève des épreuves : le vendredi 15 janvier 2027 à
/// 8 h UTC, 9 h à Paris.
const NOW: i64 = 1_800_000_000;
const DAY: i64 = 86_400;
/// Minuit à Paris, le jour de la relève : neuf heures plus tôt.
const MIDNIGHT: i64 = NOW - 9 * 3_600;

/// Les vues de chaque jour.
fn views(days: &[Harvest]) -> Vec<f64> {
    days.iter().map(|day| day.views).collect()
}

#[test]
fn a_day_without_a_post_counts_zero() {
    let posts = vec![post("a", NOW - 2 * DAY, 1_500.0, 30.0)];
    let daily = daily(
        &survey(NOW, vec![account("a", "tiktok")], posts),
        Period::Week,
    );
    assert_eq!(views(&daily.total), [0.0, 0.0, 0.0, 0.0, 1_500.0, 0.0, 0.0]);
    assert_eq!(
        daily.accounts,
        std::slice::from_ref(&daily.total),
        "le seul compte"
    );
    assert_eq!(sum(&daily.total).posts, 1);
}

#[test]
fn the_days_are_the_last_ones_of_the_calendar_in_paris() {
    let daily = daily(&survey(NOW, Vec::new(), Vec::new()), Period::Week);
    let first = daily.days[0];
    let last = daily.days[6];
    assert_eq!(
        (first.date.year, first.date.month, first.date.day),
        (2027, 1, 9)
    );
    assert_eq!((last.date.month, last.date.day), (1, 15));
    assert_eq!(last.start, MIDNIGHT);
    assert_eq!(last.weekday, 5, "un vendredi");
    assert_eq!(first.weekday, 6, "un samedi");
}

#[test]
fn the_period_runs_from_the_first_midnight_to_the_survey() {
    let first = MIDNIGHT - 6 * DAY;
    let posts = vec![
        post("a", first - 1, 1.0, 0.0),
        post("a", first, 10.0, 0.0),
        post("a", NOW, 100.0, 0.0),
        post("a", NOW + 1, 1_000.0, 0.0),
    ];
    let daily = daily(
        &survey(NOW, vec![account("a", "tiktok")], posts),
        Period::Week,
    );
    assert_eq!(views(&daily.total), [10.0, 0.0, 0.0, 0.0, 0.0, 0.0, 100.0]);
}

#[test]
fn a_day_ends_at_midnight_in_paris_across_summer_time() {
    // Le 29 mars 2026, Paris passe à l'heure d'été : ce jour a 23 heures.
    let at = parse("2026-03-30T10:00:00Z").unwrap_or_default();
    let late = parse("2026-03-29T21:59:00Z").unwrap_or_default();
    let next = parse("2026-03-29T22:00:00Z").unwrap_or_default();
    let posts = vec![post("a", late, 1.0, 0.0), post("a", next, 2.0, 0.0)];
    let daily = daily(&survey(at, vec![account("a", "x")], posts), Period::Week);
    assert_eq!(daily.days[5].date.day, 29);
    assert_eq!(views(&daily.total[5..]), [1.0, 2.0]);
    assert_eq!(daily.days[6].start - daily.days[5].start, DAY - 3_600);
}

#[test]
fn the_best_posts_are_the_most_viewed_of_the_period_five_at_most() {
    let mut posts: Vec<_> = (1..=6)
        .map(|rank| {
            post(
                "a",
                NOW - rank * DAY,
                f64::from(u8::try_from(rank).unwrap_or(0)) * 100.0,
                0.0,
            )
        })
        .collect();
    posts.push(post("a", NOW - 40 * DAY, 99_999.0, 0.0));
    posts.push(post("a", NOW - 3 * DAY + 60, 300.0, 0.0));
    let survey = survey(NOW, vec![account("a", "tiktok")], posts);
    let best = best(&survey, Period::Month, 5);
    let views: Vec<f64> = best.iter().map(|post| post.harvest.views).collect();
    assert_eq!(views, [600.0, 500.0, 400.0, 300.0, 300.0]);
    assert_eq!(best[3].at, NOW - 3 * DAY + 60, "à égalité, le plus récent");
}
