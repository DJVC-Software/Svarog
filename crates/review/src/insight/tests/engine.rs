//! Le moteur : performance relative, constats prouvés, maintenant,
//! créneaux et suggestions, sur des posts écrits par l'épreuve.

use crate::insight::engine::clock::place;
use crate::insight::engine::{Factor, Maturity, Sample, Seen, Standing, Trait, standing, study};

pub(super) const NOW: i64 = 1_800_000_000;
const DAY: i64 = 86_400;

/// Un post du compte et du réseau `on`, `back` jours avant `NOW`, de
/// `views` vues, portant `traits`.
pub(super) fn sample(on: (&str, &str), back: i64, views: f64, traits: &[(Factor, &str)]) -> Sample {
    let (account, network) = on;
    Sample {
        key: format!("{account}-{back}"),
        account: account.into(),
        network: network.into(),
        niche: None,
        at: NOW - back * DAY,
        views,
        readings: Vec::new(),
        week: None,
        maturity: Maturity::default(),
        forecast: None,
        engagement: 0.0,
        relative: None,
        seen: Seen::default(),
        trace: None,
        traits: traits
            .iter()
            .map(|(factor, level)| Trait {
                factor: *factor,
                level: (*level).into(),
            })
            .collect(),
    }
}

/// Quarante posts d'un compte, un par jour : un sur deux est une
/// question, qui fait trois fois les vues des autres.
pub(super) fn questions(network: &str, account: &str, base: f64) -> Vec<Sample> {
    (0..40)
        .map(|back| {
            let asked = back % 2 == 0;
            let views = if asked { base * 3.0 } else { base }
                * (1.0 + 0.05 * f64::from(u8::try_from(back % 3).unwrap_or_default()));
            let hook = if asked { "question" } else { "pov" };
            sample((account, network), back, views, &[(Factor::Hook, hook)])
        })
        .collect()
}

#[test]
fn a_post_is_compared_to_the_median_of_the_twenty_before_on_its_account() {
    let mut posts: Vec<Sample> = (0..25)
        .map(|back| sample(("a", "tiktok"), 30 - back, 100.0, &[]))
        .collect();
    posts.push(sample(("a", "tiktok"), 4, 300.0, &[]));
    posts.push(sample(("b", "tiktok"), 4, 5.0, &[]));
    let study = study(posts, NOW);
    let last = study
        .samples
        .iter()
        .find(|s| s.key == "a-4")
        .and_then(|s| s.relative);
    assert!(last.is_some_and(|r| (r - 3.0).abs() < 1e-9), "{last:?}");
    let lone = study
        .samples
        .iter()
        .find(|s| s.key == "b-4")
        .and_then(|s| s.relative);
    assert_eq!(lone, None, "sans trois posts avant, pas de comparaison");
}

#[test]
fn over_and_under_performing_have_their_thresholds() {
    assert_eq!(standing(1.6), Standing::Over);
    assert_eq!(standing(1.5), Standing::Usual);
    assert_eq!(standing(0.66), Standing::Under);
}

#[test]
fn a_big_account_does_not_drown_a_small_one() {
    let mut posts = questions("tiktok", "grand", 100_000.0);
    posts.extend(questions("tiktok", "petit", 2_000.0));
    let study = study(posts, NOW);
    let small = study
        .samples
        .iter()
        .filter(|s| s.account == "petit")
        .filter_map(|s| s.relative);
    assert!(small.clone().count() > 30);
    assert!(
        small.fold(0.0, f64::max) > 1.5,
        "le petit compte a aussi ses succès"
    );
}

#[test]
fn a_real_gap_with_enough_posts_is_retained_with_its_proof() -> Result<(), String> {
    let study = study(questions("tiktok", "a", 1_000.0), NOW);
    let found = study
        .findings
        .iter()
        .find(|f| f.scope.network.is_none() && f.found.level == "question")
        .ok_or("la question en accroche n'est pas retenue")?;
    assert!(found.ratio.effect > 1.5, "{found:?}");
    assert!(found.ratio.low > 1.0);
    assert!(found.with >= 5 && found.without >= 5);
    Ok(())
}

#[test]
fn fewer_than_five_posts_on_a_side_prove_nothing() {
    let mut posts: Vec<Sample> = (0..30)
        .map(|back| sample(("a", "tiktok"), back, 100.0, &[(Factor::Hook, "pov")]))
        .collect();
    for back in [31, 33, 35, 37] {
        posts.push(sample(
            ("a", "tiktok"),
            back,
            10_000.0,
            &[(Factor::Hook, "question")],
        ));
    }
    let study = study(posts, NOW);
    assert!(study.findings.iter().all(|f| f.found.level != "question"));
}

#[test]
fn noise_alone_is_not_retained() {
    let posts: Vec<Sample> = (0..60)
        .map(|back| {
            let views = 1_000.0
                * (1.0 + 0.3 * f64::from(u8::try_from(back * 7 % 11).unwrap_or_default()) / 11.0);
            let hook = if back % 2 == 0 { "question" } else { "pov" };
            sample(("a", "tiktok"), back, views, &[(Factor::Hook, hook)])
        })
        .collect();
    assert!(study(posts, NOW).findings.is_empty());
}

#[test]
fn the_same_posts_always_give_the_same_findings() {
    let first = study(questions("tiktok", "a", 1_000.0), NOW);
    let second = study(questions("tiktok", "a", 1_000.0), NOW);
    assert_eq!(first.findings, second.findings);
}

#[test]
fn a_factor_can_hold_on_one_network_and_not_on_another() {
    let mut posts = questions("tiktok", "tt", 1_000.0);
    posts.extend((0..40).map(|back| {
        let hook = if back % 2 == 0 { "question" } else { "pov" };
        sample(("li", "linkedin"), back, 500.0, &[(Factor::Hook, hook)])
    }));
    let study = study(posts, NOW);
    let on = |network: &str| {
        study
            .findings
            .iter()
            .any(|f| f.scope.network.as_deref() == Some(network) && f.found.level == "question")
    };
    assert!(on("tiktok"));
    assert!(!on("linkedin"));
}

#[test]
fn what_works_now_compares_the_last_fourteen_days_to_the_sixty_before() -> Result<(), String> {
    let posts: Vec<Sample> = (0..76)
        .map(|back| {
            let recent = back < 14;
            let views = if recent && back % 2 == 0 {
                3_000.0
            } else {
                1_000.0
            };
            let format = if back % 2 == 0 { "tutorial" } else { "vlog" };
            sample(("a", "tiktok"), back, views, &[(Factor::Format, format)])
        })
        .collect();
    let study = study(posts, NOW);
    let tutorial = study
        .trends
        .iter()
        .find(|t| t.found.level == "tutorial")
        .ok_or("le tuto n'est pas suivi")?;
    assert_eq!(
        (tutorial.recent, tutorial.before),
        (5, 30),
        "14 jours, sans les posts de moins de 72 h, puis les 60 d'avant"
    );
    assert!(tutorial.holds(), "{tutorial:?}");
    assert!(tutorial.ratio.is_some_and(|r| r.effect > 1.5));
    Ok(())
}

#[test]
fn the_grid_counts_each_slot_per_network() {
    // Une semaine d'écart : même jour, même tranche. Les trois premiers
    // n'ont pas de performance relative et ne comptent pas.
    let posts: Vec<Sample> = (1..14)
        .map(|back| sample(("a", "tiktok"), back * 7, 100.0, &[]))
        .collect();
    let study = study(posts, NOW);
    let (day, band) = place(NOW);
    let tiktok = study
        .grids
        .iter()
        .find(|g| g.network.as_deref() == Some("tiktok"));
    let cell = tiktok.map(|g| g.cells[day][band]);
    assert_eq!(cell.map(|c| c.posts), Some(10));
    assert_eq!(study.grids[0].network, None, "tous réseaux d'abord");
}

#[test]
fn the_median_of_an_even_count_is_the_middle_of_its_two_centres() {
    use crate::insight::engine::median;
    assert_eq!(median(&[4.0, 1.0, 3.0, 2.0]), Some(2.5));
    assert_eq!(median(&[5.0, 1.0, 3.0]), Some(3.0));
    assert_eq!(median(&[]), None);
}

#[test]
fn a_factor_can_hold_in_one_niche_and_not_in_another() {
    let mut posts: Vec<Sample> = questions("tiktok", "cuisine", 1_000.0);
    for post in &mut posts {
        post.niche = Some("food".into());
    }
    let mut flat: Vec<Sample> = (0..40)
        .map(|back| {
            let hook = if back % 2 == 0 { "question" } else { "pov" };
            sample(("tech", "tiktok"), back, 800.0, &[(Factor::Hook, hook)])
        })
        .collect();
    for post in &mut flat {
        post.niche = Some("tech".into());
    }
    posts.extend(flat);
    let study = study(posts, NOW);
    let in_niche = |niche: &str| {
        study.findings.iter().any(|f| {
            f.scope.niche.as_deref() == Some(niche)
                && f.scope.network.is_none()
                && f.found.level == "question"
        })
    };
    assert!(in_niche("food"));
    assert!(!in_niche("tech"));
}

#[test]
fn a_small_gap_is_not_a_finding_even_with_many_posts() {
    let posts: Vec<Sample> = (0..80)
        .map(|back| {
            let asked = back % 2 == 0;
            sample(
                ("a", "tiktok"),
                back,
                if asked { 1_100.0 } else { 1_000.0 },
                &[(Factor::Hook, if asked { "question" } else { "pov" })],
            )
        })
        .collect();
    assert!(study(posts, NOW).findings.is_empty());
}

#[test]
fn a_scope_holding_the_same_posts_does_not_repeat_a_finding() {
    let study = study(questions("tiktok", "a", 1_000.0), NOW);
    let question = study
        .findings
        .iter()
        .filter(|f| f.found.level == "question");
    let scopes: Vec<Option<&str>> = question.map(|f| f.scope.network.as_deref()).collect();
    assert_eq!(
        scopes,
        [None],
        "tous réseaux suffit : TikTok porte les mêmes posts"
    );
}
