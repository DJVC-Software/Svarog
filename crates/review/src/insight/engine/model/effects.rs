//! Les effets démêlés (SV-458) : pour chaque niveau qui a sa colonne,
//! l'écart rétréci entre les posts qui l'ont et ceux qui ont un autre
//! niveau du même facteur, toutes choses égales par ailleurs ; sur tous
//! les réseaux, et sur chaque réseau pour les interactions déclarées.
//!
//! **Les intervalles** sont ceux de la loi a posteriori du ridge :
//! `β | y ~ N(β̂, σ² A⁻¹)`, où `A⁻¹` est déjà là et `σ²` est le bruit
//! `RSS / (n − tr H)`. Un effet est un contraste `c` des coefficients :
//! `ln(effet) = cᵀβ̂`, de variance `σ² cᵀ A⁻¹ c`. Sous « pas d'effet », cette
//! variance est plus large que celle de `cᵀβ̂` (`σ² A⁻¹ XᵀX A⁻¹`) : la
//! p-valeur qui en sort est prudente, ce que Benjamini-Hochberg demande.
//!
//! **Ce qu'un post seul peut faire** : les valeurs ajustées des posts qui
//! ont le niveau, plus les résidus « un post à la fois » de tous, des
//! erreurs hors échantillon (jackknife, Barber et al. 2021) ; leurs
//! déciles.

use std::collections::BTreeMap;

use super::design::{Class, Design, Role};
use super::tune::Tuned;
use crate::insight::engine::evidence::{Ratio, Z_MAX, Z80, Z95};
use crate::insight::engine::fdr::Ledger;
use crate::insight::engine::findings::{Finding, Tested};
use crate::insight::engine::ranks::erfc;
use crate::insight::engine::sample::{Sample, Trait};
use crate::insight::engine::scope::Scope;
use crate::insight::engine::sides::PROOF;
use crate::insight::engine::stats::as_f64;
use crate::insight::engine::verdict::spread;

/// Ce que les effets lisent de l'ajustement.
pub(crate) struct Fit<'a> {
    pub design: &'a Design,
    pub tuned: &'a Tuned,
    pub samples: &'a [Sample],
}

/// Un contraste : des coefficients pondérés, et ses deux côtés.
struct Contrast {
    weights: Vec<(usize, f64)>,
    with: Vec<usize>,
    without: Vec<usize>,
}

/// Les effets de `fit`, chacun inscrit à `ledger`.
pub(crate) fn effects(fit: &Fit<'_>, ledger: &mut Ledger) -> Vec<Tested> {
    let mut tested = Vec::new();
    for column in &fit.design.columns {
        let (found, network) = match &column.role {
            Role::Level(found) => (found, None),
            Role::Cross { network, of } => (of, Some(network.as_str())),
            _ => continue,
        };
        let Some(contrast) = contrast(fit, found, network) else {
            continue;
        };
        let Some(finding) = finding(fit, found, network, &contrast) else {
            continue;
        };
        let place = ledger.test(finding.ratio.p, Vec::new());
        tested.push(Tested { finding, place });
    }
    tested
}

/// Le contraste de `found` parmi les posts de `network` (tous sans) :
/// la moyenne des colonnes du facteur chez ceux qui ont le niveau, moins
/// celle chez ceux qui en ont un autre. Les colonnes d'un post sont ses
/// effets principaux, et sur un réseau ses interactions.
fn contrast(fit: &Fit<'_>, found: &Trait, network: Option<&str>) -> Option<Contrast> {
    let design = fit.design;
    let factor = found.factor;
    let (mut with, mut without) = (Vec::new(), Vec::new());
    for (row, place) in design.samples.iter().enumerate() {
        let sample = &fit.samples[*place];
        if network.is_some_and(|n| n != sample.network) {
            continue;
        }
        if sample.has(factor, &found.level) {
            with.push(row);
        } else if factor.many() || sample.knows(factor) {
            without.push(row);
        }
    }
    if with.len() < PROOF || without.len() < PROOF {
        return None;
    }
    let summed = weights(design, (&with, &without), found, network);
    Some(Contrast {
        weights: summed.into_iter().collect(),
        with,
        without,
    })
}

/// Les poids du contraste, un par colonne : `+1/n` sur les colonnes du
/// facteur des posts qui ont le niveau, `−1/n` sur celles des autres.
fn weights(
    design: &Design,
    (with, without): (&[usize], &[usize]),
    found: &Trait,
    network: Option<&str>,
) -> BTreeMap<usize, f64> {
    let mut summed = BTreeMap::new();
    let sides: &[(&[usize], f64)] = if found.factor.many() {
        &[(with, 1.0)]
    } else {
        &[(with, 1.0), (without, -1.0)]
    };
    for (rows, sign) in sides {
        let share = sign / as_f64(rows.len());
        for row in *rows {
            for column in &design.rows[*row] {
                if belongs(design, *column, found, network) {
                    *summed.entry(*column).or_default() += share;
                }
            }
        }
    }
    summed
}

/// Vrai si `column` compte dans le contraste de `found` : un mot ou un
/// hashtag n'est comparé qu'à son absence, un autre facteur à tous ses
/// niveaux.
fn belongs(design: &Design, column: usize, found: &Trait, network: Option<&str>) -> bool {
    let Some(column) = design.columns.get(column) else {
        return false;
    };
    match (&column.class, &column.role) {
        (_, Role::Level(level)) if found.factor.many() => level == found,
        (Class::Main(factor), _) => *factor == found.factor,
        (Class::Cross(factor), Role::Cross { network: on, .. }) => {
            *factor == found.factor && network == Some(on.as_str())
        }
        _ => false,
    }
}

/// L'effet du contraste, ses intervalles et ce qu'un post seul fait.
fn finding(
    fit: &Fit<'_>,
    found: &Trait,
    network: Option<&str>,
    contrast: &Contrast,
) -> Option<Finding> {
    let (centre, deviation) = posterior(fit, contrast);
    let ratio = ratio(centre, deviation);
    Some(Finding {
        scope: Scope {
            network: network.map(str::to_owned),
            niche: None,
        },
        found: found.clone(),
        ratio,
        with: contrast.with.len(),
        without: contrast.without.len(),
        spread: alone(fit, contrast)?,
        word: None,
    })
}

/// L'effet `exp(centre)` d'une loi a posteriori normale en log d'écart
/// type `deviation`, ses intervalles à 80 et 95 % et sa p-valeur.
pub(super) fn ratio(centre: f64, deviation: f64) -> Ratio {
    let z = if deviation > 0.0 {
        (centre / deviation).clamp(-Z_MAX, Z_MAX)
    } else {
        0.0
    };
    let bound = |width: f64| (centre + width * deviation).exp();
    Ratio {
        effect: centre.exp(),
        low: bound(-Z95),
        high: bound(Z95),
        low80: bound(-Z80),
        high80: bound(Z80),
        z,
        p: erfc(z.abs() / std::f64::consts::SQRT_2).min(1.0),
    }
}

/// `cᵀβ̂` et `√(σ² cᵀ A⁻¹ c)`, l'effet en log et son écart type a
/// posteriori.
fn posterior(fit: &Fit<'_>, contrast: &Contrast) -> (f64, f64) {
    let state = &fit.tuned.state;
    let p = fit.design.columns.len();
    let weights = &contrast.weights;
    let centre: f64 = weights.iter().map(|(j, w)| w * state.beta[*j]).sum();
    let mut quadratic = 0.0;
    for (j, a) in weights {
        for (k, b) in weights {
            quadratic += a * b * state.inverse[j * p + k];
        }
    }
    (centre, (fit.tuned.noise * quadratic.max(0.0)).sqrt())
}

/// Les déciles de ce que fait un post qui a le niveau : sa valeur ajustée
/// moyenne, plus chaque résidu « un post à la fois » des posts comparés.
fn alone(fit: &Fit<'_>, contrast: &Contrast) -> Option<crate::insight::engine::verdict::Spread> {
    let state = &fit.tuned.state;
    let y = &fit.design.y;
    let with = contrast.with.iter();
    let centre = with.map(|row| state.fitted[*row]).sum::<f64>() / as_f64(contrast.with.len());
    let compared = contrast.with.iter().chain(&contrast.without);
    let values: Vec<f64> = compared
        .map(|row| {
            let out = (1.0 - state.leverage[*row]).max(1e-6);
            (centre + (y[*row] - state.fitted[*row]) / out).exp()
        })
        .collect();
    spread(&values)
}
