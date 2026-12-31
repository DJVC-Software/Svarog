//! Le modèle qui démêle les facteurs (SV-458), sur des posts simulés :
//! deux facteurs confondus dont un seul compte, des posts sans aucun
//! effet, la mise en commun, les interactions déclarées et le mois.

use super::engine::{NOW, sample};
use super::fdr::Draw;
use crate::insight::engine::model::design::{Class, Tier, design};
use crate::insight::engine::model::tune::{CROSS, PRIOR, diagonal};
use crate::insight::engine::{Factor, Finding, Sample, Study, Word, study};

const SHORT: &str = "moins de 15 s";
const LONG: &str = "1 à 3 min";
const EVENING: &str = "18–21 h";
const MORNING: &str = "9–12 h";

/// L'effet estimé de `level` de `factor`, tous réseaux.
fn estimate<'a>(study: &'a Study, factor: Factor, level: &str) -> Option<&'a Finding> {
    study
        .model
        .estimates
        .iter()
        .find(|f| f.scope.network.is_none() && f.found.factor == factor && f.found.level == level)
}

/// 200 posts d'un compte : la moitié sont courts, et les courts sortent
/// le soir 85 fois sur 100, les longs 15. Seule la durée compte : un
/// post court fait deux fois les vues d'un long.
fn confounded(seed: u64) -> Vec<Sample> {
    let mut draw = Draw(seed);
    (8..208)
        .map(|back| {
            let short = draw.next() < 0.5;
            let evening = draw.next() < if short { 0.85 } else { 0.15 };
            let views = 1_000.0 * if short { 2.0 } else { 1.0 } * (0.5 * draw.normal()).exp();
            let traits = [
                (Factor::Duration, if short { SHORT } else { LONG }),
                (Factor::Hour, if evening { EVENING } else { MORNING }),
            ];
            sample(("a", "tiktok"), back, views, &traits)
        })
        .collect()
}

#[test]
fn of_two_confounded_factors_the_model_credits_the_one_that_counts() -> Result<(), String> {
    let study = study(confounded(0x0c0f_0001), NOW);
    let short = estimate(&study, Factor::Duration, SHORT).ok_or("la durée est estimée")?;
    let evening = estimate(&study, Factor::Hour, EVENING).ok_or("l'heure est estimée")?;
    let described = (study.findings.iter().chain(&study.leads))
        .find(|f| f.scope.network.is_none() && f.found.level == EVENING)
        .ok_or("l'écart du soir est décrit")?;
    assert!(
        described.ratio.effect > 1.3,
        "décrit, le soir paraît payer : {:?}",
        described.ratio
    );
    assert!(short.ratio.effect > 1.6, "la durée : {:?}", short.ratio);
    assert_eq!(short.word, None, "les estimations n'ont pas de mot");
    assert!(
        (0.85..1.18).contains(&evening.ratio.effect),
        "démêlé, le soir revient près de ×1 : {:?}",
        evening.ratio
    );
    let kept = |level: &str| study.model.effects.iter().any(|f| f.found.level == level);
    assert!(kept(SHORT) && !kept(EVENING), "{:?}", study.model.effects);
    Ok(())
}

/// 200 posts de deux comptes sur deux réseaux, dont les vues ne
/// dépendent de rien ; accroche, format, durée et heure tirés à part.
fn null_posts(seed: u64) -> Vec<Sample> {
    let mut draw = Draw(seed);
    let mut posts = Vec::new();
    for (account, network) in [("a", "tiktok"), ("b", "instagram")] {
        for back in 8..108 {
            let views = 1_000.0 * (0.8 * draw.normal()).exp();
            let traits = [
                (Factor::Hook, draw.pick(&["question", "pov", "chiffre"])),
                (Factor::Format, draw.pick(&["tuto", "vlog", "liste"])),
                (Factor::Duration, draw.pick(&[SHORT, LONG, "30 à 60 s"])),
                (Factor::Hour, draw.pick(&[EVENING, MORNING, "12–15 h"])),
            ];
            posts.push(sample((account, network), back, views, &traits));
        }
    }
    posts
}

#[test]
fn without_any_effect_the_shrunken_effects_stay_near_one() {
    const DRAWS: u64 = 20;
    let (mut gaps, mut alarms) = (Vec::new(), 0);
    for draw in 0..DRAWS {
        let study = study(null_posts(0x0e11_0000 + draw), NOW);
        gaps.extend(
            study
                .model
                .estimates
                .iter()
                .map(|f| f.ratio.effect.ln().abs()),
        );
        alarms += u64::from(!study.model.effects.is_empty());
    }
    gaps.sort_by(f64::total_cmp);
    let typical = gaps.get(gaps.len() * 95 / 100).copied().unwrap_or(0.0);
    let widest = gaps.last().copied().unwrap_or(0.0);
    assert!(!gaps.is_empty(), "des effets sont estimés");
    assert!(
        typical < 1.05_f64.ln(),
        "95 % des effets sous ×{:.3}",
        typical.exp()
    );
    assert!(
        widest < 1.25_f64.ln(),
        "le plus loin de ×1 : ×{:.3}",
        widest.exp()
    );
    assert!(
        alarms * 10 <= DRAWS,
        "{alarms} tirages sur {DRAWS} gardent un effet"
    );
}

/// `accounts` comptes de `posts` posts chacun, sur un réseau chacun : un
/// compte seul sur son réseau se met en commun au niveau du réseau.
fn accounts(accounts: usize, posts: i64) -> Vec<Sample> {
    let mut draw = Draw(5);
    let names = ["a", "b", "c", "d"];
    let mut all = Vec::new();
    for name in names.iter().take(accounts) {
        for back in 8..8 + posts {
            let views = 1_000.0 * (0.5 * draw.normal()).exp();
            let hook = draw.pick(&["question", "pov"]);
            all.push(sample((name, name), back, views, &[(Factor::Hook, hook)]));
        }
    }
    all
}

fn tau(study: &Study, tier: Tier) -> Option<(f64, bool)> {
    let pooling = study.model.poolings.iter().find(|p| p.tier == tier)?;
    Some((pooling.tau, pooling.estimated))
}

#[test]
fn the_pooling_scale_stays_at_its_prior_until_three_groups_of_thirty() {
    let two = study(accounts(2, 60), NOW);
    assert_eq!(tau(&two, Tier::Network), Some((PRIOR, false)));
    let three = study(accounts(3, 40), NOW);
    let found = tau(&three, Tier::Network);
    assert!(found.is_some_and(|(_, estimated)| estimated), "{found:?}");
}

/// Trois comptes de 60 posts sur trois réseaux : partout, la question
/// fait deux fois les vues des autres accroches.
fn common(seed: u64) -> Vec<Sample> {
    let mut draw = Draw(seed);
    let mut all = Vec::new();
    for name in ["a", "b", "c"] {
        for back in 8..68 {
            let asked = draw.next() < 0.5;
            let views = 1_000.0 * if asked { 2.0 } else { 1.0 } * (0.3 * draw.normal()).exp();
            let hook = if asked { "question" } else { "pov" };
            all.push(sample((name, name), back, views, &[(Factor::Hook, hook)]));
        }
    }
    all
}

#[test]
fn an_effect_shared_by_every_group_stays_common() -> Result<(), String> {
    let study = study(common(0xc0_44), NOW);
    let asked = estimate(&study, Factor::Hook, "question").ok_or("la question est estimée")?;
    assert!(asked.ratio.effect > 1.6, "{:?}", asked.ratio);
    let kept = study
        .model
        .effects
        .iter()
        .any(|f| f.found.level == "question");
    assert!(kept, "les écarts des comptes ne la font pas disparaître");
    Ok(())
}

/// `count` posts, la moitié sur `TikTok`, la moitié sur `Instagram` ; le
/// soir paie sur `TikTok` seulement.
fn two_networks(count: i64) -> Vec<Sample> {
    let mut draw = Draw(9);
    (0..count)
        .map(|rank| {
            let on = if rank % 2 == 0 {
                ("a", "tiktok")
            } else {
                ("b", "instagram")
            };
            let evening = draw.next() < 0.5;
            let up = evening && on.1 == "tiktok";
            let views = 1_000.0 * if up { 2.5 } else { 1.0 } * (0.4 * draw.normal()).exp();
            let slot = if evening {
                "mardi 18–21 h"
            } else {
                "mardi 9–12 h"
            };
            sample(on, 8 + rank / 2, views, &[(Factor::Slot, slot)])
        })
        .collect()
}

#[test]
fn a_declared_interaction_opens_only_past_its_threshold() {
    let on_networks = |study: &Study| {
        (study.model.estimates.iter())
            .filter(|f| f.scope.network.as_deref() == Some("tiktok"))
            .find(|f| f.found.level == "mardi 18–21 h")
            .map(|f| f.ratio.effect)
    };
    assert_eq!(on_networks(&study(two_networks(50), NOW)), None);
    let found = on_networks(&study(two_networks(160), NOW));
    assert!(found.is_some_and(|effect| effect > 1.8), "{found:?}");
}

#[test]
fn an_interaction_is_penalised_four_times_its_factor() -> Result<(), String> {
    let posts = study(two_networks(160), NOW).samples;
    let design = design(&posts).ok_or("une matrice")?;
    let penalties = [(Class::Main(Factor::Slot), 3.0)].into_iter().collect();
    let diagonal = diagonal(&design, &penalties);
    for (column, penalty) in design.columns.iter().zip(diagonal) {
        match column.class {
            Class::Main(Factor::Slot) => assert!((penalty - 3.0).abs() < 1e-12),
            Class::Cross(Factor::Slot) => assert!((penalty - CROSS * 3.0).abs() < 1e-12),
            _ => {}
        }
    }
    let crossed = design
        .columns
        .iter()
        .any(|c| c.class == Class::Cross(Factor::Slot));
    assert!(crossed, "l'interaction est dans la matrice");
    Ok(())
}

#[test]
fn a_finding_described_factor_by_factor_is_never_solid() {
    let study = study(confounded(0x0c0f_0002), NOW);
    let words = study
        .findings
        .iter()
        .chain(&study.leads)
        .filter_map(|f| f.word);
    assert!(words.into_iter().all(|word| word <= Word::Likely));
}

#[test]
fn the_same_posts_always_give_the_same_model() {
    let posts = confounded(0x0c0f_0003);
    assert_eq!(study(posts.clone(), NOW).model, study(posts, NOW).model);
}

#[test]
fn what_viewers_did_never_enters_the_model() -> Result<(), String> {
    let posts: Vec<Sample> = study(confounded(0x0c0f_0004), NOW)
        .samples
        .into_iter()
        .map(|mut post| {
            let high = post.has(Factor::Duration, SHORT);
            let level = if high { "élevée" } else { "faible" };
            post.traits.push(crate::insight::engine::Trait {
                factor: Factor::Retention,
                level: level.into(),
            });
            post
        })
        .collect();
    let design = design(&posts).ok_or("une matrice")?;
    let outcome = design
        .columns
        .iter()
        .any(|c| c.class == Class::Main(Factor::Retention));
    assert!(!outcome, "une rétention se constate, elle n'explique pas");
    Ok(())
}
