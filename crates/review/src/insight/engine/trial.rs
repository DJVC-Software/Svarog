//! Les essais (SV-462) : deux variantes d'un facteur, publiées dans un
//! ordre tiré au hasard, et jugées par un test de permutation sur la
//! performance corrigée par l'ordinaire du compte.
//!
//! Un écart décrit (§3 de `moteur.md`) ou démêlé (§4) dit ce qui est allé
//! avec plus de vues ; seul un essai randomisé peut dire ce qu'une
//! variante **cause**, parce que rien de ce qui fait les vues n'a choisi
//! quel post la porterait.
//!
//! **Règle d'arrêt annoncée d'avance** : l'essai se juge à 25, 50 et 75 %
//! des blocs prévus, où il ne conclut que si `p < 0,001` (Haybittle 1971,
//! Peto 1976), puis à 100 %, où il conclut si `p < 0,05`. Entre deux
//! contrôles, rien n'est dit de l'écart : un coup d'œil libre à chaque
//! post gonflerait les fausses alertes. Un essai n'entre pas au registre
//! des fausses découvertes : c'est un test annoncé d'avance, avec son
//! propre risque, pas un écart cherché parmi des centaines.

pub(crate) mod cuped;
pub(crate) mod next;
pub(crate) mod permute;
pub(crate) mod plan;
pub(crate) mod power;

use std::collections::BTreeMap;

use serde::{Deserialize, Serialize};

use super::evidence::{Ratio, Z_MAX, Z80, Z95};
use super::sample::{Factor, Sample};
use super::stats::as_f64;
use super::verdict::{Word, word};

/// Le seuil d'un contrôle intermédiaire.
const EARLY: f64 = 0.001;

/// Une des deux variantes.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub(crate) enum Arm {
    A,
    B,
}

/// Comment les variantes se publient.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub(crate) enum Kind {
    /// L'une après l'autre, par blocs ABBA ou BAAB.
    #[default]
    Order,
    /// Par paires de Trial Reels d'Instagram, publiées ensemble à des
    /// non-abonnés : AB ou BA, l'ordre de publication de la paire.
    Reels,
}

/// Un essai déclaré.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub(crate) struct Plan {
    pub account: String,
    pub factor: Factor,
    /// Le niveau de la variante A, puis celui de B.
    pub levels: [String; 2],
    /// L'écart visé, ×1,3 : 1,3.
    pub target: f64,
    pub per_arm: usize,
    /// Le bruit du compte d'où vient `per_arm`, en log.
    pub noise: f64,
    pub declared: i64,
    pub seed: u64,
    #[serde(default)]
    pub kind: Kind,
    /// Les posts marqués, dans l'ordre de publication : le `i`-ème porte
    /// la `i`-ème variante de l'ordre.
    #[serde(default)]
    pub posts: Vec<String>,
    /// `(x, y)` de chaque post marqué dès qu'il a ses vues à J+7 (§13.3 de
    /// `moteur.md`), gardés : un essai de 200 posts dure plus que les 90
    /// jours où l'histoire garde un post.
    #[serde(default)]
    pub known: BTreeMap<String, [f64; 2]>,
}

/// Un post marqué : ce qu'on sait de lui, et sa variante.
#[derive(Clone, Copy)]
struct Marked<'a> {
    point: Option<(f64, f64)>,
    sample: Option<&'a Sample>,
    arm: Arm,
}

/// Ce qu'un essai dit.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) enum Verdict {
    /// Pas encore concluant : il faut `more` posts de plus, et `young`
    /// des posts marqués attendent leurs vues à J+7.
    Waiting { more: usize, young: usize },
    /// B face à A, jugé sur `blocks` blocs.
    Found {
        ratio: Ratio,
        word: Word,
        blocks: usize,
    },
    /// Tous les posts prévus jugés, aucun écart prouvé.
    Nothing { ratio: Ratio },
}

/// Un essai jugé.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) struct Outcome {
    pub verdict: Verdict,
    /// Les posts marqués, et ceux qui ne portent pas le niveau prévu.
    pub marked: usize,
    pub astray: usize,
    /// Le dernier contrôle passé : ses blocs et sa p-valeur.
    pub look: Option<(usize, f64)>,
}

/// L'essai `plan` jugé sur `samples`.
pub(crate) fn judge(plan: &Plan, samples: &[Sample]) -> Outcome {
    let order = plan.order();
    let posts: Vec<Marked<'_>> = plan
        .posts
        .iter()
        .zip(&order)
        .map(|(key, arm)| {
            let sample = samples.iter().find(|s| &s.key == key);
            let kept = plan.known.get(key).map(|[x, y]| (*x, *y));
            Marked {
                point: kept.or_else(|| sample.and_then(cuped::point)),
                sample,
                arm: *arm,
            }
        })
        .collect();
    let astray = posts
        .iter()
        .filter(|post| {
            let wanted = &plan.levels[usize::from(post.arm == Arm::B)];
            (post.sample)
                .and_then(|s| s.level(plan.factor))
                .is_some_and(|level| level != wanted)
        })
        .count();
    let size = plan.kind.size();
    let ready = ready(&posts, size);
    let young = posts.iter().filter(|post| post.point.is_none()).count();
    let (verdict, look) = verdict(plan, &posts, ready, young);
    Outcome {
        verdict,
        marked: posts.len(),
        astray,
        look,
    }
}

/// Les blocs complets, depuis le premier, dont chaque post a ses vues à
/// J+7 : les contrôles se suivent dans le temps.
fn ready(posts: &[Marked<'_>], size: usize) -> usize {
    posts
        .chunks(size)
        .take_while(|block| block.len() == size && block.iter().all(|post| post.point.is_some()))
        .count()
}

/// Le verdict au dernier contrôle passé.
fn verdict(
    plan: &Plan,
    posts: &[Marked<'_>],
    ready: usize,
    young: usize,
) -> (Verdict, Option<(usize, f64)>) {
    let size = plan.kind.size();
    let planned = plan.planned().div_ceil(size);
    let waiting = Verdict::Waiting {
        more: plan.planned().saturating_sub(posts.len()),
        young,
    };
    let Some(blocks) = (1..=4)
        .rev()
        .map(|quarter| (planned * quarter).div_ceil(4))
        .find(|look| *look <= ready && *look > 0)
    else {
        return (waiting, None);
    };
    let Some((ratio, p)) = measure(plan, &posts[..blocks * size]) else {
        return (waiting, None);
    };
    let last = blocks >= planned;
    let found = p < if last { power::ALPHA } else { EARLY };
    let verdict = match (found, last) {
        (true, _) => Verdict::Found {
            ratio,
            word: word(&ratio, true).unwrap_or(Word::Likely),
            blocks,
        },
        (false, true) => Verdict::Nothing { ratio },
        (false, false) => waiting,
    };
    (verdict, Some((blocks, p)))
}

/// L'écart de B face à A sur `posts`, blocs complets, et sa p-valeur de
/// permutation.
fn measure(plan: &Plan, posts: &[Marked<'_>]) -> Option<(Ratio, f64)> {
    let points: Vec<(f64, f64)> = posts.iter().map(|post| post.point).collect::<Option<_>>()?;
    let values = cuped::adjusted(&points, cuped::theta(&points));
    let arms: Vec<Arm> = posts.iter().map(|post| post.arm).collect();
    let contributions: Vec<f64> = values
        .chunks(plan.kind.size())
        .zip(arms.chunks(plan.kind.size()))
        .map(|(block, arms)| {
            block
                .iter()
                .zip(arms)
                .map(|(v, arm)| if *arm == Arm::B { *v } else { -v })
                .sum()
        })
        .collect();
    let p = permute::p_value(&contributions, plan.seed ^ as_u64(posts.len()));
    Some((ratio(&values, &arms, p)?, p))
}

/// Le rapport de B à A, ses intervalles d'après l'écart type des deux
/// moyennes (variance commune aux deux variantes), et `p`.
fn ratio(values: &[f64], arms: &[Arm], p: f64) -> Option<Ratio> {
    let side = |wanted: Arm| -> Vec<f64> {
        values
            .iter()
            .zip(arms)
            .filter(|(_, arm)| **arm == wanted)
            .map(|(v, _)| *v)
            .collect()
    };
    let (a, b) = (side(Arm::A), side(Arm::B));
    let mean = |v: &[f64]| v.iter().sum::<f64>() / as_f64(v.len());
    let (ma, mb) = (mean(&a), mean(&b));
    let dof = as_f64(a.len() + b.len()).max(3.0) - 2.0;
    let square: f64 = a.iter().map(|v| (v - ma).powi(2)).sum::<f64>()
        + b.iter().map(|v| (v - mb).powi(2)).sum::<f64>();
    let spread = (square / dof * (1.0 / as_f64(a.len()) + 1.0 / as_f64(b.len()))).sqrt();
    let centre = mb - ma;
    if !centre.is_finite() || a.is_empty() || b.is_empty() {
        return None;
    }
    let z = if spread > 0.0 { centre / spread } else { 0.0 };
    let bound = |width: f64| (centre + width * spread).exp();
    Some(Ratio {
        effect: centre.exp(),
        low: bound(-Z95),
        high: bound(Z95),
        low80: bound(-Z80),
        high80: bound(Z80),
        z: z.clamp(-Z_MAX, Z_MAX),
        p,
    })
}

const fn as_u64(value: usize) -> u64 {
    value as u64
}
