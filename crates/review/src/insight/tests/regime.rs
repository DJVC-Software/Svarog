//! Les changements de régime (SV-461), sur des séries simulées semées :
//! une rupture franche retrouvée près de sa date, aucune sur du bruit, la
//! rupture de mesure des Shorts posée d'office, et la référence qui repart
//! du nouveau régime.

use super::engine::{NOW, sample};
use super::fdr::Draw;
use crate::insight::engine::{Cause, SHORTS, Sample, Shift, study};

const DAY: i64 = 86_400;
/// Les séries simulées : 60 posts, la rupture au 31e.
const POSTS: usize = 60;
const BREAK: usize = 30;
const DRAWS: u64 = 100;

/// `count` posts d'un compte, un par jour, d'écart type `noise` en log ;
/// à partir du post `at` (dans l'ordre de publication), l'ordinaire est
/// multiplié par `factor`.
fn series(seed: u64, count: usize, noise: f64, (at, factor): (usize, f64)) -> Vec<Sample> {
    let mut draw = Draw(seed);
    let last = i64::try_from(count).unwrap_or_default() + 8;
    (0..count)
        .map(|place| {
            let level = if place >= at { factor } else { 1.0 };
            let views = 1_000.0 * level * (noise * draw.normal()).exp();
            let back = last - i64::try_from(place).unwrap_or_default();
            sample(("a", "tiktok"), back, views, &[])
        })
        .collect()
}

/// Les ruptures repérées dans `posts`, par le rang de leur premier post.
fn found(posts: Vec<Sample>) -> Vec<usize> {
    let mut at: Vec<i64> = posts.iter().map(|s| s.at).collect();
    at.sort_unstable();
    study(posts, NOW)
        .shifts
        .iter()
        .filter(|shift| shift.cause == Cause::Detected)
        .filter_map(|shift| at.iter().position(|t| *t == shift.at))
        .collect()
}

/// La rupture repérée à ±3 posts de [`BREAK`], et le nombre de posts
/// d'après qu'il a fallu publier pour qu'elle le soit.
fn caught(posts: &[Sample]) -> Option<usize> {
    let near = |found: &[usize]| found.iter().any(|start| start.abs_diff(BREAK) <= 3);
    if !near(&found(posts.to_vec())) {
        return None;
    }
    (1..=POSTS - BREAK).find(|after| near(&found(posts[..BREAK + after].to_vec())))
}

/// Sur `DRAWS` séries de rupture `factor` à l'écart type `noise` : les
/// séries où elle est retrouvée, et le délai médian.
fn detection(noise: f64, factor: f64) -> (usize, usize) {
    let mut delays: Vec<usize> = (0..DRAWS)
        .filter_map(|draw| caught(&series(0xb0c0 + draw, POSTS, noise, (BREAK, factor))))
        .collect();
    delays.sort_unstable();
    let median = delays.get(delays.len() / 2).copied().unwrap_or_default();
    (delays.len(), median)
}

#[test]
fn a_clear_drop_is_found_within_three_posts_of_its_date() {
    // ×0,3 à un écart type de 0,6 : deux écarts types.
    let (hits, delay) = detection(0.6, 0.3);
    assert!(hits >= 80, "{hits} sur {DRAWS} retrouvées à ±3 posts");
    assert!(delay <= 10, "délai médian {delay} posts");
}

#[test]
fn a_clear_rise_is_found_within_three_posts_of_its_date() {
    let (hits, delay) = detection(0.6, 3.3);
    assert!(hits >= 80, "{hits} sur {DRAWS} retrouvées à ±3 posts");
    assert!(delay <= 10, "délai médian {delay} posts");
}

#[test]
fn noise_alone_raises_no_break_in_nine_series_out_of_ten() {
    let alarms: usize = (0..DRAWS)
        .map(|draw| usize::from(!found(series(0xa0a0 + draw, POSTS, 0.6, (0, 1.0))).is_empty()))
        .sum();
    assert!(alarms <= 10, "{alarms} fausses alertes sur {DRAWS}");
}

/// Des posts d'un compte, un tous les deux jours, autour du 31 mars 2025,
/// sans aucun changement de niveau.
fn around_shorts(network: &str) -> Vec<Sample> {
    let mut draw = Draw(7);
    (0..40)
        .map(|place: i64| {
            let views = 1_000.0 * (0.3 * draw.normal()).exp();
            let mut post = sample(("yt", network), 0, views, &[]);
            post.at = SHORTS + (place - 20) * 2 * DAY + 3_600;
            post.key = format!("yt-{place}");
            post
        })
        .collect()
}

#[test]
fn the_shorts_measure_change_is_set_on_youtube_only() {
    let shifts = study(around_shorts("youtube"), NOW).shifts;
    assert_eq!(
        shifts
            .iter()
            .map(|shift| (shift.cause, shift.at, shift.posts))
            .collect::<Vec<_>>(),
        [(Cause::Measure, SHORTS, 20)]
    );
    assert!(study(around_shorts("tiktok"), NOW).shifts.is_empty());
}

/// 30 posts à 1 000 vues puis 30 à 3 000, à peine bruités.
fn tripled() -> Vec<Sample> {
    series(3, POSTS, 0.05, (BREAK, 3.0))
}

#[test]
fn after_a_break_the_account_is_compared_to_its_new_ordinary() -> Result<(), String> {
    let study = study(tripled(), NOW);
    let [shift] = study.shifts.as_slice() else {
        return Err(format!("une rupture attendue : {:?}", study.shifts));
    };
    assert_eq!((shift.cause, shift.posts), (Cause::Detected, POSTS - BREAK));
    assert!((shift.factor - 3.0).abs() < 0.3, "×{}", shift.factor);
    let mut after: Vec<&Sample> = study.samples.iter().filter(|s| s.at >= shift.at).collect();
    after.sort_by_key(|s| s.at);
    // Sans recentrage, le premier post d'après ferait ×3 et les vingt
    // suivants le feraient aussi ; ici, tous font leur ordinaire.
    for post in after {
        let relative = post.relative.ok_or("une performance relative")?;
        assert!((relative - 1.0).abs() < 0.25, "{} : ×{relative}", post.key);
    }
    Ok(())
}

#[test]
fn the_same_posts_always_give_the_same_breaks() {
    let shifts = |seed| -> Vec<Shift> { study(series(seed, POSTS, 0.6, (BREAK, 0.3)), NOW).shifts };
    assert_eq!(shifts(11), shifts(11));
}

#[test]
fn a_short_dip_that_comes_back_is_not_a_new_ordinary() {
    // 30 posts à 1 000 vues, 6 à 300, puis 30 à 1 000 : le creux finit
    // avant que l'ordinaire ait changé.
    let mut draw = Draw(5);
    let posts: Vec<Sample> = (0..66_i64)
        .map(|place| {
            let level = if (30..36).contains(&place) { 0.3 } else { 1.0 };
            let views = 1_000.0 * level * (0.05 * draw.normal()).exp();
            sample(("a", "tiktok"), 74 - place, views, &[])
        })
        .collect();
    let shifts = study(posts, NOW).shifts;
    let flat = shifts
        .iter()
        .find(|shift| (0.87..1.15).contains(&shift.factor));
    assert!(flat.is_none(), "{shifts:?}");
}
