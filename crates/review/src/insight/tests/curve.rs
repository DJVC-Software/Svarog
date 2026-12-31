//! La courbe de rétention d'un post (SV-464) : le fichier qu'on donne
//! pour lui, et les décrochages qu'on y lit.

use std::fmt::Write as _;

use svarog_timeline::MomentKind;

use crate::insight::engine::drops::hazard::spikes;
use crate::insight::export::curve;

type TestResult = Result<(), Box<dyn std::error::Error>>;

/// Une courbe qui perd 2 % de ses spectateurs par seconde, et `extra` de
/// plus pendant la seconde `at`.
fn steady(seconds: usize, at: usize, extra: f64) -> Vec<f64> {
    let mut held = 1.0;
    (0..=seconds)
        .map(|second| {
            let now = held;
            held *= 0.98 - if second == at { extra } else { 0.0 };
            now
        })
        .collect()
}

#[test]
fn a_french_curve_in_seconds_is_read_point_by_point() -> TestResult {
    let text = "\u{feff}Seconde;Restants (%)\n0;100\n0:01;91,5\n2;88\n4;84\n6;80,2\n";
    let read = curve(text.as_bytes(), None)?;
    assert_eq!(read.len(), 7, "de 0 à 6 s");
    assert!((read[1] - 0.915).abs() < 1e-9);
    assert!((read[3] - 0.86).abs() < 1e-9, "entre 2 et 4 s, interpolée");
    Ok(())
}

#[test]
fn the_youtube_analytics_fields_are_read_in_parts_of_the_length() -> TestResult {
    let mut text = String::from("elapsedVideoTimeRatio,audienceWatchRatio\n");
    for rank in 1..=100 {
        let ratio = f64::from(rank) / 100.0;
        let _ = writeln!(text, "{ratio},{}", 1.0 - 0.5 * ratio);
    }
    let read = curve(text.as_bytes(), Some(40.0))?;
    assert_eq!(read.len(), 41, "100 points sur 40 s, un par seconde");
    assert!((read[20] - 0.75).abs() < 1e-9);
    Ok(())
}

#[test]
fn a_curve_in_parts_of_an_unknown_length_is_refused() {
    let text = "elapsedVideoTimeRatio,audienceWatchRatio\n0.5,0.8\n1.0,0.6\n";
    let refused = curve(text.as_bytes(), None).map_err(|refusal| refusal.to_string());
    assert!(refused.is_err_and(|why| why.contains("durée de cette vidéo")));
}

#[test]
fn a_file_without_time_and_share_columns_says_what_to_write() {
    let refused = curve(b"Titre,Vues\nUn post,120\n", None).map_err(|r| r.to_string());
    assert!(refused.is_err_and(|why| why.contains("« seconde »")));
}

#[test]
fn a_curve_of_a_few_seconds_is_too_short() {
    let refused = curve(b"second,percentage\n0,100\n3,70\n", None).map_err(|r| r.to_string());
    assert!(refused.is_err_and(|why| why.contains("moins de 5 secondes")));
}

#[test]
fn a_drop_beyond_the_slope_is_marked_with_the_gesture_before_it() {
    let curve = steady(30, 12, 0.06);
    let found = spikes(&curve, &[(11.6, MomentKind::Cut), (20.0, MomentKind::Text)]);
    assert_eq!(found.len(), 1);
    let spike = &found[0];
    assert!((spike.at - 12.0).abs() < 1e-9);
    assert!(spike.excess > 3.0, "×{} la pente", spike.excess);
    assert_eq!(spike.after, vec![MomentKind::Cut]);
}

#[test]
fn a_curve_that_follows_its_slope_has_no_drop() {
    assert!(spikes(&steady(30, 0, 0.0), &[]).is_empty());
}

#[test]
fn the_first_two_seconds_and_the_end_are_not_drops() {
    let mut curve = steady(30, 0, 0.3);
    // La traîne du défilement : la deuxième seconde perd encore 10 %.
    curve[2..].iter_mut().for_each(|share| *share *= 0.9);
    let end = curve.len() - 1;
    curve[end] *= 0.5;
    assert!(spikes(&curve, &[]).is_empty(), "le défilement et la fin");
}
