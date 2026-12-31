//! Le banc du modèle (SV-458) : 500 posts et quelque 200 colonnes, le
//! temps d'un ajustement complet, réglage des pénalités compris.
//!
//! **Versé au dépôt et `#[ignore]`**, comme les autres bancs : il mesure un
//! poste, pas un contrat, et ses chiffres vont au document
//! (`docs/analyse/moteur.md`), jamais dans un `assert`. On le joue en
//! profil `release` :
//!
//! ```text
//! cargo nextest run --cargo-profile release -p svarog-review \
//!     -E 'test(model_bench)' --run-ignored only --no-capture
//! ```

#![allow(clippy::print_stderr, reason = "un banc écrit ses chiffres")]

use std::time::{Duration, Instant};

use super::engine::{NOW, sample};
use super::fdr::Draw;
use crate::insight::engine::fdr::Ledger;
use crate::insight::engine::model::fit;
use crate::insight::engine::{Factor, Sample, study};

/// Les ajustements mesurés.
const RUNS: u32 = 20;

/// 500 posts de cinq comptes sur trois réseaux et deux niches, chacun
/// portant une quinzaine de facteurs à plusieurs niveaux.
fn posts() -> Vec<Sample> {
    let mut draw = Draw(0xbe_c4);
    let cells = [
        ("a", "tiktok", "food"),
        ("b", "tiktok", "tech"),
        ("c", "instagram", "food"),
        ("d", "youtube", "tech"),
        ("e", "youtube", "food"),
    ];
    let factors = factors();
    let mut all = Vec::new();
    for (account, network, niche) in cells {
        for back in 8..108 {
            let mut traits: Vec<(Factor, String)> = Vec::new();
            for (factor, names) in &factors {
                let named: Vec<&str> = names.iter().map(String::as_str).collect();
                traits.push((*factor, draw.pick(&named).to_owned()));
            }
            for tag in 0..20 {
                if draw.next() < 0.15 {
                    traits.push((Factor::Hashtag, format!("#t{tag}")));
                }
            }
            let views = 1_000.0 * (0.7 * draw.normal()).exp();
            let borrowed: Vec<(Factor, &str)> =
                traits.iter().map(|(f, l)| (*f, l.as_str())).collect();
            let mut post = sample((account, network), back, views, &borrowed);
            post.niche = Some(niche.into());
            all.push(post);
        }
    }
    all
}

/// Les facteurs des posts du banc et leurs niveaux.
fn factors() -> Vec<(Factor, Vec<String>)> {
    let levels = |n: usize| (0..n).map(|i| format!("n{i}")).collect::<Vec<_>>();
    vec![
        (Factor::Hook, levels(6)),
        (Factor::Format, levels(6)),
        (Factor::Tone, levels(4)),
        (Factor::Cta, levels(4)),
        (Factor::Structure, levels(4)),
        (Factor::Topic, levels(8)),
        (Factor::Duration, levels(5)),
        (Factor::Cuts, levels(4)),
        (Factor::Subtitles, levels(2)),
        (Factor::Weekday, levels(7)),
        (Factor::Hour, levels(8)),
    ]
}

#[test]
#[ignore = "un banc, joué à la main en release : ses chiffres vont au document"]
fn model_bench() {
    let samples = study(posts(), NOW).samples;
    let mut spent = Vec::new();
    let mut shape = (0, 0);
    for _ in 0..RUNS {
        let mut ledger = Ledger::default();
        let start = Instant::now();
        let (model, _) = fit(&samples, &mut ledger);
        spent.push(start.elapsed());
        shape = (model.posts, model.columns);
    }
    spent.sort();
    let median = spent
        .get(spent.len() / 2)
        .copied()
        .unwrap_or(Duration::ZERO);
    let worst = spent.last().copied().unwrap_or(Duration::ZERO);
    eprintln!(
        "modèle : {} posts, {} colonnes — médiane {median:?}, pire {worst:?} sur {RUNS}",
        shape.0, shape.1
    );
}
