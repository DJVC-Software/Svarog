//! L'histoire des posts : un point par relève, borné en nombre et en âge.

use crate::buffer::Survey;
use crate::buffer::tests::{post, survey};
use crate::insight::Archive;

const NOW: i64 = 1_800_000_000;
const HOUR: i64 = 3_600;
const DAY: i64 = 24 * HOUR;

/// Une relève à `at` d'un seul post, publié à `published`, avec `views`.
fn seen(at: i64, published: i64, views: f64) -> Survey {
    let mut one = post("tt", published, views, 1.0);
    one.sheet.id = "p1".into();
    survey(at, Vec::new(), vec![one])
}

#[test]
fn each_survey_adds_a_point_and_keeps_the_latest_counters() {
    let mut archive = Archive::default();
    archive.record(&seen(NOW + HOUR, NOW, 100.0));
    archive.record(&seen(NOW + 3 * HOUR, NOW, 300.0));
    assert_eq!(archive.entries.len(), 1);
    let entry = &archive.entries[0];
    let views: Vec<f64> = entry.points.iter().map(|point| point.views).collect();
    assert_eq!(views, [100.0, 300.0]);
    assert!((entry.post.harvest.views - 300.0).abs() < 1e-9);
}

#[test]
fn a_young_post_keeps_at_most_one_point_per_hour() {
    let mut archive = Archive::default();
    for minutes in [60, 80, 100, 130] {
        archive.record(&seen(NOW + minutes * 60, NOW, 10.0));
    }
    let times: Vec<i64> = archive.entries[0]
        .points
        .iter()
        .map(|p| p.at - NOW)
        .collect();
    assert_eq!(times, [3_600, 7_800]);
}

#[test]
fn an_older_post_keeps_at_most_one_point_per_day() {
    let mut archive = Archive::default();
    for hours in [72, 80, 95, 97] {
        archive.record(&seen(NOW + hours * HOUR, NOW, 10.0));
    }
    let times: Vec<i64> = archive.entries[0]
        .points
        .iter()
        .map(|p| (p.at - NOW) / HOUR)
        .collect();
    assert_eq!(times, [72, 97]);
}

#[test]
fn a_survey_read_again_adds_nothing() {
    let mut archive = Archive::default();
    let once = seen(NOW + DAY, NOW, 10.0);
    archive.record(&once);
    archive.record(&once);
    assert_eq!(archive.entries[0].points.len(), 1);
}

#[test]
fn a_post_is_forgotten_ninety_days_after_its_publication() {
    let mut archive = Archive::default();
    archive.record(&seen(NOW + DAY, NOW, 10.0));
    let mut other = post("tt", NOW + 91 * DAY, 5.0, 0.0);
    other.sheet.id = "p2".into();
    archive.record(&survey(NOW + 91 * DAY + HOUR, Vec::new(), vec![other]));
    let keys: Vec<&str> = archive
        .entries
        .iter()
        .map(|entry| entry.key.as_str())
        .collect();
    assert_eq!(keys, ["p2"]);
}

#[test]
fn a_post_without_an_identifier_is_followed_by_its_account_and_instant() {
    let mut archive = Archive::default();
    let bare = survey(NOW + HOUR, Vec::new(), vec![post("tt", NOW, 1.0, 0.0)]);
    archive.record(&bare);
    assert_eq!(archive.entries[0].key, format!("tt@{NOW}"));
}

#[test]
fn the_velocity_reads_the_views_seen_soon_after_each_age() {
    let mut archive = Archive::default();
    archive.record(&seen(NOW + HOUR + 600, NOW, 50.0));
    archive.record(&seen(NOW + 26 * HOUR, NOW, 900.0));
    archive.record(&seen(NOW + 12 * DAY, NOW, 4_000.0));
    let velocity = archive.entries[0].velocity();
    assert_eq!(velocity.hour, Some(50.0));
    assert_eq!(velocity.day, Some(900.0));
    assert_eq!(velocity.week, None, "vu trop tard pour dire +7 j");
}
