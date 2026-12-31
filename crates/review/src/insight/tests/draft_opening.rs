//! L'ouverture et le créneau prévu comme leviers du brouillon (SV-480),
//! sur des posts simulés : une accroche, un texte d'ouverture et une
//! tranche horaire qui comptent sont retrouvés avec leur signe, depuis
//! chacun des niveaux qui font moins ; ce qui ne compte pas (voix, coupe)
//! ne donne rien ; sans aucun effet, aucun levier.

use super::engine::{NOW, sample};
use super::fdr::Draw;
use crate::insight::engine::model::bench::{Bench, Level, Lever, Steer};
use crate::insight::engine::{Factor, Sample, study};

/// Ce que chaque facteur fait : l'accroche « question », un texte avant
/// 3 s, la tranche du soir, en fois les vues des autres niveaux.
struct Truth {
    question: f64,
    text: f64,
    evening: f64,
}

/// `posts` posts d'un compte `TikTok`, un par jour : accroche, texte,
/// voix et coupe avant 3 s, et tranche horaire tirés à part.
fn posts(seed: u64, truth: &Truth) -> Vec<Sample> {
    let mut draw = Draw(seed);
    (8..168)
        .map(|back| {
            let hook = draw.pick(&["question", "secret", "pov"]);
            let text = draw.pick(&["avec", "sans"]);
            let voice = draw.pick(&["avec", "sans"]);
            let cut = draw.pick(&["avec", "sans"]);
            let hour = draw.pick(&["9–12 h", "18–21 h", "12–15 h"]);
            let mut views = 1_000.0 * (0.5 * draw.normal()).exp();
            views *= if hook == "question" {
                truth.question
            } else {
                1.0
            };
            views *= if text == "avec" { truth.text } else { 1.0 };
            views *= if hour == "18–21 h" {
                truth.evening
            } else {
                1.0
            };
            let traits = [
                (Factor::Hook, hook),
                (Factor::OpeningText, text),
                (Factor::OpeningVoice, voice),
                (Factor::OpeningCut, cut),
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
        .ok_or_else(|| format!("{steer:?} {name}"))
}

/// Le levier depuis le niveau `name` de `steer`.
fn lever<'a>(bench: &'a Bench, steer: Steer, name: &str) -> Result<Option<&'a Lever>, String> {
    Ok(level(bench, steer, name)?.lever.as_ref())
}

/// Les leviers d'un facteur, depuis tous ses niveaux.
fn levers(bench: &Bench, steer: Steer) -> usize {
    let knob = bench.knobs.iter().find(|knob| knob.knob == steer);
    let levels = knob.iter().flat_map(|knob| &knob.levels);
    levels.filter(|level| level.lever.is_some()).count()
}

/// Vrai si `lever` mène à `to` avec plus de vues.
fn toward(lever: Option<&Lever>, to: impl Fn(&str) -> bool) -> bool {
    lever.is_some_and(|lever| to(&lever.to) && lever.effect > 1.0 && lever.low > 1.0)
}

/// Rien de mieux depuis ce qui va déjà avec le plus de vues, et rien
/// sur ce qui ne compte pas.
fn nothing_better(bench: &Bench) -> Result<(), String> {
    assert_eq!(
        lever(bench, Steer::Hook, "question")?,
        None,
        "rien de mieux"
    );
    assert_eq!(lever(bench, Steer::OpeningText, "avec")?, None);
    assert_eq!(lever(bench, Steer::Slot, "mardi 18–21 h")?, None);
    assert_eq!(
        levers(bench, Steer::OpeningVoice),
        0,
        "la voix ne compte pas"
    );
    assert_eq!(
        levers(bench, Steer::OpeningCut),
        0,
        "la coupe ne compte pas"
    );
    Ok(())
}

#[test]
fn an_opening_and_a_planned_slot_that_count_are_found_with_their_sign() -> Result<(), String> {
    const DRAWS: u64 = 8;
    let truth = Truth {
        question: 1.8,
        text: 1.6,
        evening: 1.8,
    };
    let mut found = [0_u64; 3];
    for draw in 0..DRAWS {
        let bench = bench(posts(0x0480_0000 + draw, &truth))?;
        let asked = |to: &str| to == "question";
        let hooked = toward(lever(&bench, Steer::Hook, "secret")?, asked)
            && toward(lever(&bench, Steer::Hook, "pov")?, asked);
        let texted = toward(lever(&bench, Steer::OpeningText, "sans")?, |to| {
            to == "avec"
        });
        let evening = |to: &str| to.ends_with("18–21 h");
        let timed = toward(lever(&bench, Steer::Slot, "lundi 9–12 h")?, evening);
        for (count, seen) in found.iter_mut().zip([hooked, texted, timed]) {
            *count += u64::from(seen);
        }
        nothing_better(&bench)?;
    }
    for (count, what) in found.iter().zip(["accroche", "texte", "créneau"]) {
        assert!(count + 1 >= DRAWS, "{what} : {count} tirages sur {DRAWS}");
    }
    Ok(())
}

#[test]
fn without_any_effect_no_opening_nor_slot_lever_is_proposed() -> Result<(), String> {
    const DRAWS: u64 = 20;
    let none = Truth {
        question: 1.0,
        text: 1.0,
        evening: 1.0,
    };
    let mut alarms = 0;
    for draw in 0..DRAWS {
        let bench = bench(posts(0x0e48_0000 + draw, &none))?;
        let steers = [
            Steer::Hook,
            Steer::OpeningText,
            Steer::OpeningVoice,
            Steer::OpeningCut,
            Steer::Slot,
        ];
        alarms += u64::from(steers.iter().any(|steer| levers(&bench, *steer) > 0));
    }
    assert_eq!(
        alarms, 0,
        "{alarms} tirages sur {DRAWS} proposent un levier"
    );
    Ok(())
}
