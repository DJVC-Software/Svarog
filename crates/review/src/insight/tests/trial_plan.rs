//! Le plan d'un essai (SV-462) : le calculateur, l'ordre ABBA semé, les
//! posts marqués au fil de leur publication, la correction CUPED, et
//! « quoi essayer ensuite ».

use super::engine::{NOW, sample};
use super::fdr::Draw;
use crate::insight::engine::trial::next::propose;
use crate::insight::engine::trial::power::{FLOOR, detectable, per_arm};
use crate::insight::engine::trial::{Arm, Kind, Plan, cuped, plan};
use crate::insight::engine::verdict::Spread;
use crate::insight::engine::{Factor, Finding, Ratio, Scope, Trait};

fn plan(kind: Kind, per_arm: usize) -> Plan {
    Plan {
        account: "a".into(),
        factor: Factor::Hook,
        levels: ["question".into(), "affirmation".into()],
        target: 1.3,
        per_arm,
        noise: 1.0,
        declared: NOW - 10 * 86_400,
        seed: 42,
        kind,
        posts: Vec::new(),
        known: std::collections::BTreeMap::new(),
    }
}

#[test]
fn the_posts_per_variant_follow_the_two_means_formula() {
    // 2 × (1,96 + 0,84)² × 1² / ln(1,3)² = 228,1 avec les quantiles
    // normaux ; ceux de Student à 115 blocs moins un en demandent 232.
    assert_eq!(per_arm(1.0, 1.3, Kind::Order), Some(232));
    // Deux fois moins de bruit, quatre fois moins de posts, et un peu
    // plus pour les blocs moins nombreux.
    assert_eq!(per_arm(0.5, 1.3, Kind::Order), Some(62));
    assert_eq!(per_arm(0.52, 1.5, Kind::Order), Some(30));
    assert_eq!(
        per_arm(0.52, 1.5, Kind::Reels),
        Some(28),
        "deux fois plus de blocs"
    );
    assert_eq!(
        per_arm(0.1, 3.0, Kind::Order),
        Some(FLOOR),
        "jamais moins que le plancher"
    );
    assert_eq!(
        per_arm(0.0, 1.3, Kind::Order),
        None,
        "sans bruit mesuré, aucun chiffre"
    );
}

#[test]
fn the_detectable_gap_answers_the_posts_per_variant() -> Result<(), &'static str> {
    // « Avec 10 posts de chaque côté, tu ne verras qu'un écart d'au moins… »
    // Cinq blocs ABBA : quatre degrés de liberté seulement.
    let seen = detectable(1.0, 10, Kind::Order);
    assert!((seen - 5.26).abs() < 0.05, "×{seen}");
    let needed = per_arm(0.7, 1.4, Kind::Order).ok_or("un bruit et un écart")?;
    assert!(detectable(0.7, needed, Kind::Order) <= 1.4);
    Ok(())
}

#[test]
fn the_order_is_drawn_in_abba_or_baab_blocks_from_its_seed() {
    let drawn = plan(Kind::Order, 40);
    let order = drawn.order();
    assert_eq!(order.len(), 80);
    let abba = [Arm::A, Arm::B, Arm::B, Arm::A];
    let baab = [Arm::B, Arm::A, Arm::A, Arm::B];
    assert!(order.chunks(4).all(|block| block == abba || block == baab));
    assert!(order.chunks(4).any(|block| block == abba));
    assert!(order.chunks(4).any(|block| block == baab));
    assert_eq!(order, drawn.order(), "le même essai, le même ordre");
    let other = Plan { seed: 43, ..drawn };
    assert_ne!(order, other.order(), "un autre essai, un autre ordre");
}

#[test]
fn trial_reels_go_by_pairs() {
    let order = plan(Kind::Reels, 12).order();
    assert!(order.chunks(2).all(|pair| pair[0] != pair[1]));
}

#[test]
fn posts_are_marked_in_publication_order_once_and_only_after_the_declaration() {
    let mut plans = vec![plan(Kind::Order, 12)];
    let mut posts = vec![sample(("a", "tiktok"), 20, 100.0, &[])];
    posts.extend((0..30).map(|day| sample(("a", "tiktok"), 9 - day, 100.0, &[])));
    posts.push(sample(("b", "tiktok"), 5, 100.0, &[]));
    assert!(plan::follow(&mut plans, &posts));
    let marked = &plans[0].posts;
    assert_eq!(marked.len(), 24, "l'essai s'arrête à ses posts prévus");
    assert_eq!(marked.first().map(String::as_str), Some("a-9"));
    assert!(
        !marked
            .iter()
            .any(|key| key == "a-20" || key.starts_with('b'))
    );
    assert!(!plan::follow(&mut plans, &posts), "rien de nouveau");
    assert_eq!(plans[0].next(), None, "complet");
}

#[test]
fn cuped_recovers_how_much_of_the_ordinary_goes_into_the_views() {
    let mut draw = Draw(7);
    let points: Vec<(f64, f64)> = (0..400)
        .map(|_| {
            let x = 7.0 + draw.normal();
            (x, 0.7 * x + 0.1 * draw.normal())
        })
        .collect();
    let theta = cuped::theta(&points);
    assert!((theta - 0.7).abs() < 0.02, "θ = {theta}");
    let flat = [(5.0, 1.0), (5.0, 2.0), (5.0, 3.0), (5.0, 4.0)];
    assert!((cuped::theta(&flat) - 1.0).abs() < f64::EPSILON);
}

/// L'effet démêlé d'une accroche : `effect`, à ±`width` en log à 95 %.
fn estimate(factor: Factor, level: &str, effect: f64, width: f64) -> Finding {
    let centre = f64::ln(effect);
    Finding {
        scope: Scope::default(),
        found: Trait {
            factor,
            level: level.into(),
        },
        ratio: Ratio {
            effect,
            low: (centre - width).exp(),
            high: (centre + width).exp(),
            low80: (centre - width * 0.65).exp(),
            high80: (centre + width * 0.65).exp(),
            z: centre / (width / 1.96),
            p: 0.5,
        },
        with: 10,
        without: 10,
        spread: Spread {
            low: 0.5,
            high: 2.0,
        },
        word: None,
    }
}

#[test]
fn thompson_top_two_proposes_the_pair_that_would_teach_the_most() {
    let estimates = [
        estimate(Factor::Hook, "question", 1.2, 0.8),
        estimate(Factor::Hook, "affirmation", 1.0, 0.3),
        estimate(Factor::Hook, "liste", 0.4, 0.2),
        // Un facteur déjà tranché : rien à y apprendre.
        estimate(Factor::Subtitles, "avec", 2.0, 0.1),
        estimate(Factor::Subtitles, "sans", 0.5, 0.1),
        // Ce que les spectateurs ont fait ne se décide pas.
        estimate(Factor::Retention, "haut", 1.1, 0.9),
        estimate(Factor::Retention, "bas", 0.9, 0.9),
    ];
    let proposed = propose(&estimates, 1);
    assert_eq!(proposed.len(), 1, "{proposed:?}");
    let first = &proposed[0];
    assert_eq!(first.factor, Factor::Hook);
    assert_eq!(
        first.levels,
        ["question".to_owned(), "affirmation".to_owned()]
    );
    assert!(first.ahead > 0.5 && first.ahead < 0.9, "{}", first.ahead);
    assert!(first.apart > 0.3, "{}", first.apart);
    assert_eq!(proposed, propose(&estimates, 1), "déterministe");
}

#[test]
fn at_most_three_trials_are_proposed() {
    let factors = [
        Factor::Hook,
        Factor::Format,
        Factor::Tone,
        Factor::Cta,
        Factor::Topic,
    ];
    let estimates: Vec<Finding> = factors
        .iter()
        .flat_map(|f| [estimate(*f, "x", 1.1, 0.6), estimate(*f, "y", 0.9, 0.6)])
        .collect();
    assert_eq!(propose(&estimates, 3).len(), 3);
}

#[test]
fn a_declared_trial_is_kept_in_the_analysis_cache_and_read_back()
-> Result<(), Box<dyn std::error::Error>> {
    use crate::insight::Places;
    use crate::insight::trials::{Declared, Trials};
    let dir = std::env::temp_dir().join(format!("svarog-essais-{}", std::process::id()));
    // Absent au premier passage : rien à retirer n'est pas un échec.
    let _ = std::fs::remove_dir_all(&dir);
    let places = Places::under(&dir, &dir);
    let mut trials = Trials::read(&places);
    assert!(trials.plans.is_empty(), "sans fichier, aucun essai");
    let declared = Declared {
        account: "a",
        factor: Factor::Hook,
        levels: ["question".into(), "affirmation".into()],
        target: 1.3,
        noise: 0.6,
        kind: Kind::Order,
    };
    assert!(trials.declare(&declared, NOW));
    assert!(
        !trials.declare(
            &Declared {
                noise: 0.0,
                ..declared
            },
            NOW
        ),
        "sans bruit, rien"
    );
    trials.write(&places)?;
    let read = Trials::read(&places);
    assert_eq!(read, trials);
    assert_eq!(
        read.plans[0].per_arm,
        per_arm(0.6, 1.3, Kind::Order).unwrap_or_default()
    );
    std::fs::remove_dir_all(&dir)?;
    Ok(())
}
