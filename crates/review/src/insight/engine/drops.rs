//! Où les gens décrochent dans le montage (SV-464, recommandation 7 de
//! `recherche-moteur-2026.md`) : la courbe de rétention seconde par
//! seconde d'un post croisée avec les gestes de son montage (coupes,
//! titres, musiques, silences).
//!
//! **Sur un post**, les décrochages ([`hazard::spikes`]) : les secondes où
//! le départ dépasse deux fois la pente que la courbe suit autour d'elles.
//!
//! **Sur tous les posts**, une étude d'événements : pour chaque genre de
//! geste, l'excès de départ dans la seconde qui suit, chaque post comparé
//! à ses propres secondes sans geste ([`excess`]). Tous réseaux, puis par
//! réseau ; au moins 5 posts qui montrent le geste ; l'effet est la
//! médiane des excès, ses intervalles d'un bootstrap semé, sa p-valeur du
//! test des signes ([`signed`]), **inscrite au registre commun** et
//! jugée par Benjamini-Hochberg avec les autres écarts (SV-457).
//!
//! **« Solide » est permis ici**, quand un écart facteur par facteur s'en
//! tient à « probable » : chaque post se compare à lui-même, ce qui le
//! distingue des autres posts s'annule, et l'instant d'un autre geste est
//! écarté. Ce qui se passe à l'image à ce moment-là, que le montage ne
//! nomme pas, reste confondu : les phrases disent « va avec », jamais
//! « fait partir ».

mod excess;
pub(crate) mod hazard;
mod signed;

use std::collections::BTreeSet;

use svarog_timeline::MomentKind;

use super::Ratio;
use super::fdr::Ledger;
use super::sample::Sample;
use super::scope::Scope;
use super::sides::PROOF;
use super::stats::seed;
use super::verdict::{Word, word};

/// La courbe d'un post et les gestes de son montage.
#[derive(Clone, Debug, Default, PartialEq)]
pub(crate) struct Trace {
    /// La part des spectateurs encore là à chaque seconde, depuis 0.
    pub curve: Vec<f64>,
    /// Les gestes du montage, en secondes ; vide pour un post qui ne vient
    /// pas de Svarog.
    pub moments: Vec<(f64, MomentKind)>,
}

/// L'excès de départ qui suit un genre de geste.
#[derive(Clone, Debug, PartialEq)]
pub(crate) struct Excess {
    pub scope: Scope,
    pub kind: MomentKind,
    /// Les départs de la seconde qui suit, face aux secondes sans geste.
    pub ratio: Ratio,
    /// Les posts qui montrent ce geste.
    pub posts: usize,
    /// Son mot, une fois le registre jugé.
    pub word: Option<Word>,
}

/// Ce que l'étude d'événements a donné.
#[derive(Clone, Debug, Default, PartialEq)]
pub(crate) struct Drops {
    /// Retenus par le registre, les plus forts d'abord.
    pub kept: Vec<Excess>,
    /// Les pistes : au moins 15 %, assez probables, non retenues.
    pub leads: Vec<Excess>,
    /// Les excès testés.
    pub tested: usize,
    /// Les posts qui ont une courbe et des gestes.
    pub posts: usize,
}

/// Un excès testé et sa place au registre.
#[derive(Clone, Debug)]
pub(crate) struct Tested {
    excess: Excess,
    place: usize,
}

/// Teste l'excès de départ de chaque geste sur les posts de `samples` qui
/// ont une courbe, et l'inscrit à `ledger`.
pub(crate) fn test(samples: &[Sample], ledger: &mut Ledger) -> Vec<Tested> {
    let traced: Vec<&Sample> = samples.iter().filter(|s| s.trace.is_some()).collect();
    let networks: BTreeSet<&str> = traced.iter().map(|s| s.network.as_str()).collect();
    let mut scopes = vec![Scope::default()];
    scopes.extend(networks.into_iter().map(|network| Scope {
        network: Some(network.to_owned()),
        niche: None,
    }));
    let mut seen = BTreeSet::new();
    let mut tested = Vec::new();
    for scope in scopes {
        let inside: Vec<&Sample> = traced.iter().copied().filter(|s| scope.holds(s)).collect();
        for kind in MomentKind::ALL {
            if let Some(drop) = compare(&scope, &inside, kind, &mut seen) {
                let place = ledger.test(drop.ratio.p, Vec::new());
                tested.push(Tested {
                    excess: drop,
                    place,
                });
            }
        }
    }
    tested
}

/// L'excès de `kind` dans `scope` ; rien sous [`PROOF`] posts, ou si les
/// mêmes posts ont déjà été comparés (un réseau seul dans l'analyse).
fn compare(
    scope: &Scope,
    inside: &[&Sample],
    kind: MomentKind,
    seen: &mut BTreeSet<(MomentKind, u64)>,
) -> Option<Excess> {
    let (mut gaps, mut keys) = (Vec::new(), String::new());
    for sample in inside {
        let trace = sample.trace.as_ref()?;
        if let Some(gap) = excess::excess(&trace.curve, &trace.moments, kind) {
            gaps.push(gap);
            keys.push_str(&sample.key);
        }
    }
    if gaps.len() < PROOF || !seen.insert((kind, seed(&keys))) {
        return None;
    }
    let named = format!("decrochage{scope:?}{kind:?}");
    Some(Excess {
        scope: scope.clone(),
        kind,
        ratio: signed::ratio(&gaps, seed(&named))?,
        posts: gaps.len(),
        word: None,
    })
}

/// Les excès retenus selon `verdicts`, et les pistes ; `samples` dit
/// combien de posts ont une courbe et des gestes.
pub(crate) fn settle(tested: Vec<Tested>, verdicts: &[bool], samples: &[Sample]) -> Drops {
    let count = tested.len();
    let (mut kept, mut leads) = (Vec::new(), Vec::new());
    for Tested {
        excess: mut drop,
        place,
    } in tested
    {
        if !drop.ratio.meaningful() {
            continue;
        }
        let strong = word(&drop.ratio, true).filter(|said| *said >= Word::Likely);
        let retained = verdicts.get(place).copied().unwrap_or(false) && strong.is_some();
        drop.word = word(&drop.ratio, retained);
        match (retained, drop.word) {
            (true, _) => kept.push(drop),
            (false, Some(_)) => leads.push(drop),
            (false, None) => {}
        }
    }
    // Tous réseaux d'abord, puis les plus grands écarts.
    for list in [&mut kept, &mut leads] {
        list.sort_by(|a, b| {
            let (wide, size) = (
                |d: &Excess| d.scope.network.is_some(),
                |d: &Excess| d.ratio.effect.ln().abs(),
            );
            wide(a).cmp(&wide(b)).then(size(b).total_cmp(&size(a)))
        });
    }
    let posts = (samples.iter())
        .filter_map(|sample| sample.trace.as_ref())
        .filter(|trace| !trace.moments.is_empty())
        .count();
    Drops {
        kept,
        leads,
        tested: count,
        posts,
    }
}
