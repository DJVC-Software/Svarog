//! Prévoir un brouillon (SV-463), sur des posts simulés : un levier qui
//! compte est proposé avec son signe et un intervalle qui couvre le vrai
//! effet ; sans effet, aucun levier ; sous 30 posts terminés, silence.

use super::engine::{NOW, sample};
use super::fdr::Draw;
use crate::insight::engine::model::bench::{Bench, FLOOR, Level, Steer};
use crate::insight::engine::{Factor, Sample, study};

const SHORT: &str = "moins de 15 s";
const LONG: &str = "1 à 3 min";

/// `posts` posts d'un compte `TikTok`, un par jour : durée, sous-titres
/// et musique tirés à part, l'heure au hasard. Un post court fait
/// `short` fois les vues d'un long ; un post avec musique, `music` fois
/// celles d'un post sans.
fn posts(seed: u64, posts: i64, (short, music): (f64, f64)) -> Vec<Sample> {
    let mut draw = Draw(seed);
    (8..8 + posts)
        .map(|back| {
            let duration = draw.pick(&[SHORT, LONG]);
            let subtitles = draw.pick(&["avec", "sans"]);
            let scored = draw.pick(&["avec", "sans"]);
            let hour = draw.pick(&["9–12 h", "18–21 h", "12–15 h"]);
            let mut views = 1_000.0 * (0.5 * draw.normal()).exp();
            views *= if duration == SHORT { short } else { 1.0 };
            views *= if scored == "avec" { music } else { 1.0 };
            let traits = [
                (Factor::Duration, duration),
                (Factor::Subtitles, subtitles),
                (Factor::Music, scored),
                (Factor::Hour, hour),
            ];
            sample(("a", "tiktok"), back, views, &traits)
        })
        .collect()
}

/// Le banc `TikTok` de ces posts.
fn bench(samples: Vec<Sample>) -> Result<Bench, String> {
    let study = study(samples, NOW);
    let found = study.model.benches.iter().find(|b| b.network == "tiktok");
    found
        .cloned()
        .ok_or_else(|| "un banc pour TikTok".to_owned())
}

/// Le niveau `name` de `steer` dans `bench`.
fn level<'a>(bench: &'a Bench, steer: Steer, name: &str) -> Result<&'a Level, String> {
    let knob = bench.knobs.iter().find(|knob| knob.knob == steer);
    let levels = knob.map(|knob| knob.levels.as_slice()).unwrap_or_default();
    (levels.iter())
        .find(|level| level.name.as_deref() == Some(name))
        .ok_or_else(|| format!("{steer:?} {name} : {bench:?}"))
}

/// Tous les leviers d'un banc.
fn levers(bench: &Bench) -> usize {
    let levels = bench.knobs.iter().flat_map(|knob| &knob.levels);
    levels.filter(|level| level.lever.is_some()).count()
}

#[test]
fn a_lever_that_counts_is_proposed_with_its_sign_and_the_true_effect() -> Result<(), String> {
    const DRAWS: u64 = 6;
    let mut covered = 0;
    for draw in 0..DRAWS {
        let bench = bench(posts(0x0463_0000 + draw, 160, (2.0, 0.6)))?;
        let long = level(&bench, Steer::Duration, LONG)?;
        let shorter = long.lever.as_ref().ok_or(format!("{bench:?}"))?;
        assert_eq!(shorter.to, SHORT);
        assert!(shorter.effect > 1.3, "{shorter:?}");
        let silence = level(&bench, Steer::Music, "avec")?;
        let quieter = silence.lever.as_ref().ok_or(format!("{bench:?}"))?;
        assert_eq!(quieter.to, "sans", "sans musique va avec plus de vues");
        let short = level(&bench, Steer::Duration, SHORT)?;
        assert_eq!(short.lever, None, "rien de mieux qu'un post court");
        let subtitled = level(&bench, Steer::Subtitles, "sans")?;
        assert_eq!(subtitled.lever, None, "les sous-titres ne comptent pas");
        let truth = |ratio: &crate::insight::engine::Ratio, value: f64| {
            (ratio.low..=ratio.high).contains(&value)
        };
        covered += u64::from(truth(&shorter.ratio, 2.0) && truth(&quieter.ratio, 1.0 / 0.6));
    }
    assert!(
        covered + 1 >= DRAWS,
        "{covered} tirages sur {DRAWS} couvrent"
    );
    Ok(())
}

#[test]
fn without_any_effect_no_lever_is_proposed() -> Result<(), String> {
    const DRAWS: u64 = 20;
    let mut alarms = 0;
    for draw in 0..DRAWS {
        let bench = bench(posts(0x0e46_0000 + draw, 160, (1.0, 1.0)))?;
        assert_eq!(bench.silent, None);
        alarms += u64::from(levers(&bench) > 0);
    }
    assert_eq!(
        alarms, 0,
        "{alarms} tirages sur {DRAWS} proposent un levier"
    );
    Ok(())
}

#[test]
fn under_thirty_finished_posts_nothing_is_foreseen() -> Result<(), String> {
    let few = i64::try_from(FLOOR).map_err(|e| e.to_string())? + 2;
    let bench = bench(posts(0x0463_1000, few, (2.0, 1.0)))?;
    assert!(bench.posts < FLOOR, "{} posts terminés", bench.posts);
    assert_eq!(bench.silent, Some("too_few_posts"));
    assert!(bench.knobs.is_empty());
    Ok(())
}
