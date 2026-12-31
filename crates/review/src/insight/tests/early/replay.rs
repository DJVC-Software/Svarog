//! La fourchette conforme et l'histoire rejouée (SV-459), sur des
//! histoires simulées : d'où vient la fourchette, combien de fois elle
//! tient, et que rien du futur n'entre dans une prévision rejouée.

use super::{Career, DAY, Draw, HOUR, NOW, foreseen, history, lived};
use crate::insight::engine::{Basis, Sample, study};

#[test]
fn the_range_comes_from_the_network_until_the_account_has_twenty_errors() -> Result<(), String> {
    let mut draw = Draw::new(3);
    let mut posts = history(("grand", "tiktok"), 60, 1_000.0, &mut draw);
    posts.extend(history(("petit", "tiktok"), 8, 1_000.0, &mut draw));
    let career = Career {
        last: 1_000.0,
        tau: 8.0,
    };
    posts.push(lived(("grand", "tiktok"), 6 * HOUR, career));
    posts.push(lived(("petit", "tiktok"), 6 * HOUR, career));
    let study = study(posts, NOW);
    let big = foreseen(&study, &format!("grand-{}", 6 * HOUR)).ok_or("pas de prévision")?;
    let small = foreseen(&study, &format!("petit-{}", 6 * HOUR)).ok_or("pas de prévision")?;
    assert_eq!((big.basis, small.basis), (Basis::Account, Basis::Network));
    let (low, high) = small.range.ok_or("pas de fourchette")?;
    assert!(low < small.views && small.views < high);
    Ok(())
}

#[test]
fn without_twenty_known_errors_the_range_is_wide() -> Result<(), String> {
    let mut draw = Draw::new(5);
    let mut posts = history(("a", "tiktok"), 12, 1_000.0, &mut draw);
    posts.push(lived(
        ("a", "tiktok"),
        6 * HOUR,
        Career {
            last: 1_000.0,
            tau: 8.0,
        },
    ));
    let forecast =
        foreseen(&study(posts, NOW), &format!("a-{}", 6 * HOUR)).ok_or("pas de prévision")?;
    assert_eq!((forecast.basis, forecast.range), (Basis::Wide, None));
    Ok(())
}

#[test]
fn the_replayed_range_holds_about_eight_times_out_of_ten() {
    let mut draw = Draw::new(42);
    let mut posts = history(("a", "tiktok"), 80, 1_000.0, &mut draw);
    posts.extend(history(("b", "tiktok"), 80, 5_000.0, &mut draw));
    let study = study(posts, NOW);
    let hours: Vec<i64> = study.foresight.checks.iter().map(|c| c.hours).collect();
    assert_eq!(hours, [1, 6, 24]);
    for check in &study.foresight.checks {
        #[expect(clippy::cast_precision_loss, reason = "des comptes de posts")]
        let share = check.inside as f64 / check.framed.max(1) as f64;
        assert!(check.framed >= 100, "{check:?}");
        assert!((0.7..=0.92).contains(&share), "{share} à {} h", check.hours);
        assert!(check.error.is_some_and(f64::is_finite), "{check:?}");
    }
}

#[test]
fn the_errors_shrink_as_the_post_ages() {
    let mut draw = Draw::new(9);
    let posts = history(("a", "tiktok"), 120, 1_000.0, &mut draw);
    let study = study(posts, NOW);
    let errors: Vec<f64> = study
        .foresight
        .checks
        .iter()
        .filter_map(|c| c.error)
        .collect();
    assert_eq!(errors.len(), 3);
    assert!(errors[0] > errors[1] && errors[1] > errors[2], "{errors:?}");
}

#[test]
fn a_post_is_never_replayed_with_posts_that_had_not_finished() {
    // Trente posts publiés le même jour : quand chacun avait une heure,
    // aucun n'avait sept jours, aucun ne peut être rejoué.
    let mut draw = Draw::new(1);
    let posts: Vec<Sample> = (0..30)
        .map(|rank| {
            let career = Career {
                last: 1_000.0 * (1.0 + draw.next()),
                tau: 8.0,
            };
            lived(("a", "tiktok"), 20 * DAY + rank * 60, career)
        })
        .collect();
    let study = study(posts, NOW);
    assert!(study.foresight.checks.iter().all(|c| c.posts == 0));
}
