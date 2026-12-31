//! Les essais (SV-462), sur des essais simulés semés dont l'effet est
//! connu : un essai sans effet conclut à tort au plus au taux annoncé,
//! un essai dont l'effet vaut l'écart visé le voit au taux annoncé.

use super::engine::sample;
use super::fdr::Draw;
use crate::insight::engine::trial::power::{ALPHA, POWER, per_arm};
use crate::insight::engine::trial::{Arm, Kind, Plan, Verdict, cuped, judge, plan};
use crate::insight::engine::{Factor, Sample};

/// Les essais simulés par cas.
const DRAWS: u64 = 1_000;
/// Les posts d'histoire du compte avant l'essai.
const HISTORY: i64 = 40;
/// L'écart visé, et le bruit des vues autour de l'ordinaire.
const TARGET: f64 = 1.5;
const NOISE: f64 = 0.5;

/// Un post du compte `a`, `day` jours après le premier, de `views` vues
/// face à un ordinaire de `ordinary`.
fn post(day: i64, views: f64, ordinary: f64) -> Sample {
    let mut post = sample(("a", "tiktok"), 400 - day, views, &[]);
    post.week = Some(views);
    post.relative = Some(views / ordinary);
    post
}

/// L'ordinaire du compte au jour `day` : il grandit doucement, et sa
/// médiane glissante le mesure à 15 % près.
fn ordinary(day: i64, draw: &mut Draw) -> (f64, f64) {
    let truth = 1_000.0 * (0.004 * f64::from(i32::try_from(day).unwrap_or_default())).exp();
    (truth, truth * (0.15 * draw.normal()).exp())
}

/// L'histoire du compte, puis l'essai déclaré dessus, le bruit mesuré
/// sur l'histoire comme l'écran le mesure.
fn declared(draw: &mut Draw, kind: Kind) -> Option<(Vec<Sample>, Plan)> {
    let posts: Vec<Sample> = (0..HISTORY)
        .map(|day| {
            let (truth, seen) = ordinary(day, draw);
            post(day, truth * (NOISE * draw.normal()).exp(), seen)
        })
        .collect();
    let at = posts.last()?.at + 1;
    let noise = cuped::noise(&posts, "a", at)?.sigma;
    let plan = Plan {
        account: "a".into(),
        factor: Factor::Hook,
        levels: ["question".into(), "affirmation".into()],
        target: TARGET,
        per_arm: per_arm(noise, TARGET, kind)?,
        noise,
        declared: at,
        seed: draw.0,
        kind,
        posts: Vec::new(),
        known: std::collections::BTreeMap::new(),
    };
    Some((posts, plan))
}

/// Les posts de l'essai publiés dans l'ordre du plan, B faisant `effect`
/// fois les vues de A, jour après jour ; puis marqués.
fn run(draw: &mut Draw, plan: &mut Plan, posts: &mut Vec<Sample>, effect: f64) {
    for (rank, arm) in plan.order().into_iter().enumerate() {
        let day = HISTORY + i64::try_from(rank).unwrap_or_default();
        let (truth, seen) = ordinary(day, draw);
        let lift = if arm == Arm::B { effect } else { 1.0 };
        posts.push(post(
            day,
            truth * lift * (NOISE * draw.normal()).exp(),
            seen,
        ));
    }
    plan::follow(std::slice::from_mut(plan), posts);
}

/// Ce que l'essai conclut en suivant sa règle d'arrêt : le premier
/// contrôle (25, 50, 75, 100 % des blocs) qui conclut, ou aucun.
fn concluded(plan: &Plan, posts: &[Sample]) -> Option<f64> {
    let blocks = plan.planned() / plan.kind.size();
    let mut partial = plan.clone();
    for quarter in 1..=4 {
        let shown = blocks * quarter / 4 * plan.kind.size();
        partial.posts = plan.posts.iter().take(shown).cloned().collect();
        if let Verdict::Found { ratio, .. } = judge(&partial, posts).verdict {
            return Some(ratio.effect);
        }
    }
    None
}

/// Sur [`DRAWS`] essais : ceux qui concluent à B au-dessus de A, et
/// ceux qui concluent l'inverse.
fn rates(effect: f64, kind: Kind, salt: u64) -> (u64, u64) {
    let (mut up, mut down) = (0, 0);
    for rank in 0..DRAWS {
        let mut draw = Draw(salt + rank);
        let Some((mut posts, mut plan)) = declared(&mut draw, kind) else {
            continue;
        };
        run(&mut draw, &mut plan, &mut posts, effect);
        match concluded(&plan, &posts) {
            Some(found) if found > 1.0 => up += 1,
            Some(_) => down += 1,
            None => {}
        }
    }
    (up, down)
}

fn share(count: u64) -> f64 {
    #[expect(clippy::cast_precision_loss, reason = "un compte de tirages")]
    let share = count as f64 / DRAWS as f64;
    share
}

#[test]
fn a_trial_without_effect_concludes_wrongly_at_most_at_the_announced_rate() {
    let (up, down) = rates(1.0, Kind::Order, 0x7a1a_0000);
    let wrong = share(up + down);
    // α = 5 % ; l'erreur type de 1 000 tirages est de 0,7 point.
    assert!(wrong <= ALPHA + 0.02, "{up} + {down} sur {DRAWS}");
    assert!(
        wrong >= ALPHA - 0.03,
        "trop prudent : {up} + {down} sur {DRAWS}"
    );
}

#[test]
fn a_trial_whose_effect_is_the_target_sees_it_at_the_announced_rate() {
    let (up, down) = rates(TARGET, Kind::Order, 0x7a1b_0000);
    assert!((share(up) - POWER).abs() <= 0.05, "{up} sur {DRAWS}");
    assert_eq!(down, 0, "aucun essai ne conclut dans le mauvais sens");
}

#[test]
fn trial_reels_pairs_see_the_target_at_the_announced_rate() {
    let (up, down) = rates(TARGET, Kind::Reels, 0x7a1c_0000);
    assert!((share(up) - POWER).abs() <= 0.05, "{up} sur {DRAWS}");
    assert_eq!(down, 0);
}

#[test]
fn a_trial_reels_pair_without_effect_concludes_wrongly_at_most_at_the_announced_rate() {
    let (up, down) = rates(1.0, Kind::Reels, 0x7a1d_0000);
    assert!(
        share(up + down) <= ALPHA + 0.02,
        "{up} + {down} sur {DRAWS}"
    );
}

#[test]
fn an_unfinished_trial_says_how_many_posts_it_still_needs() -> Result<(), &'static str> {
    let mut draw = Draw(0x7a1e);
    let (mut posts, mut plan) = declared(&mut draw, Kind::Order).ok_or("le compte a son bruit")?;
    run(&mut draw, &mut plan, &mut posts, TARGET);
    plan.posts.truncate(10);
    let outcome = judge(&plan, &posts);
    let more = plan.planned() - 10;
    assert_eq!(outcome.verdict, Verdict::Waiting { more, young: 0 });
    assert_eq!(outcome.look, None, "aucun contrôle avant 25 % des blocs");
    Ok(())
}

#[test]
fn judging_a_trial_twice_says_the_same_thing() -> Result<(), &'static str> {
    let mut draw = Draw(0x7a1f);
    let (mut posts, mut plan) = declared(&mut draw, Kind::Order).ok_or("le compte a son bruit")?;
    run(&mut draw, &mut plan, &mut posts, TARGET);
    assert_eq!(judge(&plan, &posts), judge(&plan, &posts));
    Ok(())
}

#[test]
fn a_trial_keeps_its_posts_once_the_history_forgets_them() -> Result<(), &'static str> {
    let mut draw = Draw(0x7a20);
    let (mut posts, mut plan) = declared(&mut draw, Kind::Order).ok_or("le compte a son bruit")?;
    run(&mut draw, &mut plan, &mut posts, TARGET);
    let before = judge(&plan, &posts);
    // L'histoire oublie un post 90 jours après sa publication.
    let kept: Vec<Sample> = posts.into_iter().skip(60).collect();
    assert_eq!(judge(&plan, &kept), before);
    Ok(())
}
