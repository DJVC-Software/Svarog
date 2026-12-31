//! Où les gens décrochent (SV-464), sur des courbes simulées : un genre de
//! geste qui fait partir des spectateurs se retrouve, avec le bon ordre
//! de grandeur, et des courbes où aucun geste ne fait rien ne disent rien.
//! Chaque courbe passe par un fichier CSV écrit à la française, lu comme
//! la fenêtre le lit.
//!
//! **Les courbes** : 40 posts de 20 à 60 s sur deux réseaux ; un départ de
//! 30 % dans la première seconde, puis `1,2 % + 5 % · e^(−t/6)` par
//! seconde, chaque seconde multipliée par un bruit log-normal d'écart
//! type 0,35 ; des coupes tous les 2 à 5 s, deux titres, une musique sur
//! trois posts, trois silences ; la part restée, intégrée au dixième de
//! seconde, est relevée à chaque seconde au dixième de point, comme un
//! écran de statistiques l'arrondit.

use std::fmt::Write as _;

use svarog_timeline::MomentKind;

use super::engine::{NOW, sample};
use super::fdr::Draw;
use crate::insight::engine::{Study, Trace, study};
use crate::insight::export::curve;

type TestResult = Result<(), Box<dyn std::error::Error>>;

/// Les posts simulés.
const POSTS: i64 = 40;

/// Ce qu'un geste fait aux départs de la seconde qui le suit.
#[derive(Clone, Copy)]
struct Cause {
    kind: MomentKind,
    times: f64,
}

/// Les gestes d'une vidéo de `length` secondes.
fn gestures(draw: &mut Draw, length: f64) -> Vec<(f64, MomentKind)> {
    let mut moments = Vec::new();
    let mut at = 1.0 + 3.0 * draw.next();
    while at < length - 1.0 {
        moments.push((at, MomentKind::Cut));
        at += 2.0 + 3.0 * draw.next();
    }
    let mut scatter = |count: usize, kind: MomentKind, draw: &mut Draw| {
        for _ in 0..count {
            moments.push((1.0 + (length - 3.0) * draw.next(), kind));
        }
    };
    scatter(2, MomentKind::Text, draw);
    let music = usize::from(draw.next() < 1.0 / 3.0);
    scatter(music, MomentKind::Music, draw);
    scatter(3, MomentKind::Silence, draw);
    moments.sort_by(|a, b| a.0.total_cmp(&b.0));
    moments
}

/// La courbe d'une vidéo de `length` secondes aux gestes `moments`, en
/// CSV : la part restée à chaque seconde, au dixième de point.
fn written(draw: &mut Draw, length: f64, moments: &[(f64, MomentKind)], cause: Cause) -> String {
    let mut text = String::from("\u{feff}Seconde;Restants (%)\n");
    let mut held = 100.0_f64;
    let mut noise = 1.0;
    for tenth in 0..=whole(length * 10.0) {
        let t = f64::from(tenth) / 10.0;
        if tenth % 10 == 0 {
            let _ = writeln!(
                text,
                "{};{}",
                tenth / 10,
                format!("{held:.1}").replace('.', ",")
            );
            noise = (0.35 * draw.normal()).exp();
        }
        let base = if t < 1.0 {
            0.30
        } else {
            0.012 + 0.05 * (-t / 6.0).exp()
        };
        let struck = moments
            .iter()
            .any(|(at, kind)| *kind == cause.kind && (*at..at + 1.0).contains(&t));
        let rate = base * noise * if struck { cause.times } else { 1.0 };
        held *= 1.0 - (rate / 10.0).min(1.0);
    }
    text
}

#[expect(
    clippy::cast_possible_truncation,
    clippy::cast_sign_loss,
    reason = "une durée positive de quelques centaines de dixièmes"
)]
const fn whole(value: f64) -> u32 {
    value as u32
}

/// L'analyse de 40 posts simulés, tirés par `seed`, où `cause` agit.
fn studied(seed: u64, cause: Cause) -> Result<Study, Box<dyn std::error::Error>> {
    let mut draw = Draw(seed);
    let mut samples = Vec::new();
    for back in 0..POSTS {
        let network = if back % 2 == 0 { "tiktok" } else { "youtube" };
        let length = 20.0 + 40.0 * draw.next();
        let moments = gestures(&mut draw, length);
        let text = written(&mut draw, length, &moments, cause);
        let mut post = sample(("a", network), back + 1, 1_000.0, &[]);
        post.trace = Some(Trace {
            curve: curve(text.as_bytes(), None)?,
            moments,
        });
        samples.push(post);
    }
    Ok(study(samples, NOW))
}

/// Les gestes retenus tous réseaux, et leur effet.
fn kept(study: &Study) -> Vec<(MomentKind, f64)> {
    (study.drops.kept.iter())
        .filter(|excess| excess.scope.network.is_none())
        .map(|excess| (excess.kind, excess.ratio.effect))
        .collect()
}

#[test]
fn a_gesture_that_makes_viewers_leave_is_found_and_no_other() -> TestResult {
    let cause = Cause {
        kind: MomentKind::Silence,
        times: 2.0,
    };
    let (mut found, mut effects, mut others) = (0, Vec::new(), 0);
    for seed in 0..20 {
        let study = studied(4640 + seed, cause)?;
        for (kind, effect) in kept(&study) {
            if kind == MomentKind::Silence {
                found += 1;
                effects.push(effect);
            } else {
                others += 1;
            }
        }
    }
    effects.sort_by(f64::total_cmp);
    let (low, high) = (effects.first().copied(), effects.last().copied());
    assert!(found >= 18, "silence retenu dans {found} tirages sur 20");
    assert_eq!(
        others, 0,
        "aucun autre geste retenu ; effets {low:?} à {high:?}"
    );
    assert!(low.is_some_and(|low| low > 1.3), "le plus faible : {low:?}");
    assert!(
        high.is_some_and(|high| high < 2.3),
        "le plus fort : {high:?}"
    );
    Ok(())
}

#[test]
fn curves_where_no_gesture_matters_keep_nothing() -> TestResult {
    let none = Cause {
        kind: MomentKind::Silence,
        times: 1.0,
    };
    let mut kept_any = 0;
    for seed in 0..40 {
        let study = studied(9_100 + seed, none)?;
        kept_any += usize::from(!study.drops.kept.is_empty());
    }
    assert!(
        kept_any <= 2,
        "{kept_any} tirages sur 40 retiennent un geste"
    );
    Ok(())
}

#[test]
fn a_cut_that_makes_viewers_leave_is_said_solid() -> TestResult {
    let cause = Cause {
        kind: MomentKind::Cut,
        times: 2.5,
    };
    let study = studied(4_641, cause)?;
    let cut = (study.drops.kept.iter())
        .find(|excess| excess.scope.network.is_none() && excess.kind == MomentKind::Cut)
        .ok_or("coupe non retenue")?;
    assert_eq!(cut.word, Some(crate::insight::engine::Word::Solid));
    let others: Vec<(MomentKind, f64)> = (kept(&study).into_iter())
        .filter(|(kind, _)| *kind != MomentKind::Cut)
        .collect();
    assert!(
        others.is_empty(),
        "les titres juste après une coupe : {others:?}"
    );
    assert_eq!(study.drops.posts, 40);
    let first = study.drops.kept.first().ok_or("rien retenu")?;
    assert!(first.scope.network.is_none(), "tous réseaux d'abord");
    Ok(())
}
