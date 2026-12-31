//! Dire l'incertitude (SV-457) : les mots fixés par la probabilité, des
//! intervalles qui leur répondent, ce qu'un post seul peut faire, et le
//! découpage réseau × niche testé seulement après ses parents.

use super::engine::{NOW, questions, sample};
use crate::insight::engine::verdict::word;
use crate::insight::engine::{Factor, Ratio, Sample, Word, study};

/// Un rapport à `z` écarts types de ×1.
fn at(z: f64) -> Ratio {
    Ratio {
        effect: 2.0,
        low: 1.0,
        high: 4.0,
        low80: 1.5,
        high80: 3.0,
        z,
        p: 0.5,
    }
}

#[test]
fn the_word_follows_the_probability_that_the_effect_is_above_one() {
    // P(effet > 1) = Φ(z) : 0,85 ; 0,95 ; 0,99 ; 0,69.
    assert_eq!(word(&at(1.036), true), Some(Word::Hint));
    assert_eq!(word(&at(1.645), true), Some(Word::Likely));
    assert_eq!(word(&at(2.326), true), Some(Word::Solid));
    assert_eq!(word(&at(0.5), true), None);
    assert_eq!(
        word(&at(-2.326), true),
        Some(Word::Solid),
        "un effet sous ×1 se juge de son côté"
    );
}

#[test]
fn a_gap_the_false_discovery_control_rejects_is_at_most_a_lead() {
    assert_eq!(word(&at(3.0), false), Some(Word::Hint));
}

#[test]
fn a_solid_finding_has_its_95_interval_clear_of_one_and_a_likely_one_its_80() -> Result<(), String>
{
    let study = study(questions("tiktok", "a", 1_000.0), NOW);
    assert!(!study.findings.is_empty());
    for finding in &study.findings {
        let r = finding.ratio;
        let clear = |low: f64, high: f64| low > 1.0 || high < 1.0;
        let interval = match finding.word {
            Some(Word::Solid) => (r.low, r.high),
            Some(Word::Likely) => (r.low80, r.high80),
            other => {
                return Err(format!(
                    "un constat retenu dit au moins « probable » : {other:?}"
                ));
            }
        };
        assert!(clear(interval.0, interval.1), "{finding:?}");
        assert!(r.low <= r.low80 && r.low80 <= r.effect && r.effect <= r.high80);
        assert!(r.high80 <= r.high);
    }
    Ok(())
}

#[test]
fn the_prediction_interval_holds_eight_posts_out_of_ten() -> Result<(), String> {
    let posts: Vec<Sample> = (3..63)
        .map(|back| {
            let asked = back % 2 == 0;
            // Des vues étalées : de ×0,5 à ×5 selon le rang.
            let spread = 0.5 + 0.15 * f64::from(u8::try_from(back % 31).unwrap_or_default());
            let views = if asked { 3_000.0 } else { 1_000.0 } * spread;
            let hook = if asked { "question" } else { "pov" };
            sample(("a", "tiktok"), back, views, &[(Factor::Hook, hook)])
        })
        .collect();
    let study = study(posts, NOW);
    let found = study
        .findings
        .iter()
        .chain(&study.leads)
        .find(|f| f.found.level == "question")
        .ok_or("la question n'est pas testée")?;
    let like: Vec<f64> = study
        .samples
        .iter()
        .filter(|s| s.has(Factor::Hook, "question"))
        .filter_map(|s| s.relative)
        .collect();
    let inside = like
        .iter()
        .filter(|r| (found.spread.low..=found.spread.high).contains(r))
        .count();
    let share = f64::from(u32::try_from(inside).unwrap_or_default())
        / f64::from(u32::try_from(like.len()).unwrap_or(1));
    assert!((0.75..=0.9).contains(&share), "{share} des posts dedans");
    Ok(())
}

/// Quatre comptes, un par réseau et par niche : la question fait `up` fois
/// les vues des autres sur `TikTok` en cuisine et sur `Instagram` en
/// tech, `down` fois dans les deux autres cases.
fn crossed(up: f64, down: f64) -> Vec<Sample> {
    let cells = [
        ("a", "tiktok", "food", up),
        ("b", "tiktok", "tech", down),
        ("c", "instagram", "food", down),
        ("d", "instagram", "tech", up),
    ];
    let mut posts = Vec::new();
    for (account, network, niche, gap) in cells {
        for back in 3..43 {
            let asked = back % 2 == 0;
            let noise = 1.0 + 0.05 * f64::from(u8::try_from(back % 3).unwrap_or_default());
            let views = 1_000.0 * noise * if asked { gap } else { 1.0 };
            let hook = if asked { "question" } else { "pov" };
            let mut post = sample((account, network), back, views, &[(Factor::Hook, hook)]);
            post.niche = Some(niche.into());
            posts.push(post);
        }
    }
    posts
}

fn nested_question(posts: Vec<Sample>) -> bool {
    study(posts, NOW).findings.iter().any(|f| {
        f.scope.network.is_some() && f.scope.niche.is_some() && f.found.level == "question"
    })
}

#[test]
fn a_network_within_a_niche_is_tested_only_when_a_parent_holds() {
    assert!(
        !nested_question(crossed(3.0, 1.0 / 3.0)),
        "ni le réseau seul ni la niche seule ne tiennent : la case n'est pas testée"
    );
    assert!(
        nested_question(crossed(3.0, 1.5)),
        "le réseau tient : ses cases se testent"
    );
}
