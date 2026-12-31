//! Prévoir un brouillon (SV-463, SV-480) : ce que le modèle de SV-458
//! dit d'un post à venir, réduit, réseau par réseau, à ce que le serveur
//! MCP doit additionner pour situer le montage ouvert.
//!
//! **La ligne du brouillon** se pose sur les colonnes du modèle
//! (`design.columns`) : ce que le montage fixe (durée, cadence des
//! coupes, sous-titres, musique, ouverture et accroche, série) et le
//! créneau prévu prennent la colonne de leur niveau ; ce que le brouillon
//! ne connaît pas (format, sujet, texte, compte parmi ceux du réseau, le
//! créneau quand rien n'est prévu) prend sa moyenne sur les posts du
//! réseau ; le mois est celui du post le plus récent. La prévision est
//! `xᵀβ`, à laquelle s'ajoutent les résidus « un post à la fois » des
//! posts du réseau, comme `effects::alone` : leurs déciles donnent les
//! « 8 fois sur 10 ».
//!
//! **Ce qui part au serveur** n'est ni un post ni une matrice : pour
//! chaque facteur que le montage fixe, chaque niveau et ce qu'il ajoute
//! en log (`xᵀβ` de ses colonnes), et le levier qui va avec lui s'il y en
//! a un. Le serveur décrit le montage, choisit les niveaux, additionne
//! (`crates/mcp/src/tools/timeline/checks/forecast.rs`).
//!
//! **Les leviers** : passer d'un niveau à un autre change `xᵀβ` de
//! `Δᵀβ`, d'écart type a posteriori `√(σ² ΔᵀA⁻¹Δ)`. Les changements
//! possibles s'inscrivent à un registre à eux, jugé par
//! Benjamini-Hochberg (`levers.rs`) ; n'est gardé, pour chaque niveau de
//! départ, que le meilleur changement retenu, d'au moins 15 % et au moins
//! « probable ».

mod choices;
mod levers;
mod terms;

use std::collections::BTreeSet;

use serde::Serialize;

use super::effects::Fit;
use crate::insight::engine::age::Maturity;
use crate::insight::engine::sample::{Factor, Sample};
use crate::insight::engine::stats::as_f64;
use crate::insight::engine::verdict::quantile;

/// Les posts terminés qu'il faut sur un réseau pour en prévoir un.
pub(crate) const FLOOR: usize = 30;

/// Ce que le montage fixe, et que le brouillon décrit.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
pub(crate) enum Steer {
    Duration,
    Cuts,
    Subtitles,
    Music,
    /// L'accroche du catalogue (SV-438) que l'ouverture désigne.
    Hook,
    /// Un texte avant 3 s, une voix avant 3 s, une coupe avant 3 s
    /// (SV-460).
    OpeningText,
    OpeningVoice,
    OpeningCut,
    /// Le jour et l'heure de publication, que le montage ne dit pas : le
    /// créneau prévu, réglé dans Contrôle, ou sa moyenne (SV-480).
    Slot,
    /// Le dossier du projet ; pas un levier.
    Series,
}

impl Steer {
    /// Les facteurs du modèle qu'il fixe.
    pub(crate) const fn factors(self) -> &'static [Factor] {
        match self {
            Self::Duration => &[Factor::Duration],
            Self::Cuts => &[Factor::Cuts],
            Self::Subtitles => &[Factor::Subtitles],
            Self::Music => &[Factor::Music],
            Self::Hook => &[Factor::Hook],
            Self::OpeningText => &[Factor::OpeningText],
            Self::OpeningVoice => &[Factor::OpeningVoice],
            Self::OpeningCut => &[Factor::OpeningCut],
            Self::Slot => &[Factor::Weekday, Factor::Hour, Factor::Slot],
            Self::Series => &[Factor::Series],
        }
    }
}

/// Ce que le serveur lit pour prévoir un brouillon sur un réseau.
#[derive(Clone, Debug, PartialEq, Serialize)]
pub(crate) struct Bench {
    /// Le réseau Buffer.
    pub network: String,
    /// Les posts terminés du réseau, qui ont leur performance relative.
    pub posts: usize,
    /// Pourquoi rien ne se prévoit : `too_few_posts`, `no_model`.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub silent: Option<&'static str>,
    /// La part des écarts des posts du réseau que le modèle prédit hors
    /// échantillon, parfois négative.
    pub explained: f64,
    /// `xᵀβ` de ce qui ne dépend pas du montage.
    pub base: f64,
    /// Les déciles 1, 5 et 9 des résidus « un post à la fois ».
    pub spread: [f64; 3],
    pub knobs: Vec<Knob>,
}

/// Un facteur que le montage fixe, et ses niveaux.
#[derive(Clone, Debug, PartialEq, Serialize)]
pub(crate) struct Knob {
    pub knob: Steer,
    pub levels: Vec<Level>,
}

/// Un niveau, comment le reconnaître sur le montage, ce qu'il ajoute.
#[derive(Clone, Debug, Default, PartialEq, Serialize)]
pub(crate) struct Level {
    /// Son nom ; rien pour « inconnu », pris à sa moyenne sur le réseau.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub name: Option<String>,
    /// Une tranche : sa borne basse, et sa borne haute exclue ; pour un
    /// créneau, ses heures à Paris.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub min: Option<f64>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub max: Option<f64>,
    /// Avec ou sans.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub value: Option<bool>,
    /// Le jour d'un créneau, depuis lundi (0).
    #[serde(skip_serializing_if = "Option::is_none")]
    pub day: Option<usize>,
    /// Une série ou une accroche que le modèle connaît trop peu pour lui
    /// donner sa colonne.
    #[serde(skip_serializing_if = "std::ops::Not::not")]
    pub rest: bool,
    /// Aucun niveau du facteur : une ouverture où aucune accroche ne se
    /// devine.
    #[serde(skip_serializing_if = "std::ops::Not::not")]
    pub absent: bool,
    /// Ce qu'il ajoute, en log.
    pub mean: f64,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub lever: Option<Lever>,
}

/// Le meilleur changement depuis un niveau.
#[derive(Clone, Debug, PartialEq, Serialize)]
pub(crate) struct Lever {
    /// Le niveau vers lequel changer.
    pub to: String,
    /// L'effet du changement et son intervalle à 80 %.
    pub effect: f64,
    pub low: f64,
    pub high: f64,
    /// `probable` ou `solide`.
    pub word: &'static str,
    /// L'effet et ses intervalles, pour les épreuves.
    #[serde(skip)]
    pub ratio: crate::insight::engine::evidence::Ratio,
}

/// Le banc de chaque réseau des posts de `samples`, prévu par `fit` s'il
/// y a un modèle.
pub(crate) fn benches(samples: &[Sample], fit: Option<&Fit<'_>>) -> Vec<Bench> {
    let networks: BTreeSet<&str> = samples.iter().map(|s| s.network.as_str()).collect();
    networks
        .into_iter()
        .filter(|network| !network.is_empty())
        .map(|network| {
            let posts = finished(samples, network);
            let told = (posts >= FLOOR)
                .then(|| fit.and_then(|fit| told(fit, network, posts)))
                .flatten();
            told.unwrap_or_else(|| silent(network, posts))
        })
        .collect()
}

/// Les posts terminés de `network` qui ont leur performance relative.
fn finished(samples: &[Sample], network: &str) -> usize {
    samples
        .iter()
        .filter(|s| s.network == network && s.relative.is_some())
        .filter(|s| matches!(s.maturity, Maturity::Measured | Maturity::Late))
        .count()
}

/// Un banc qui se tait, et pourquoi.
fn silent(network: &str, posts: usize) -> Bench {
    Bench {
        network: network.to_owned(),
        posts,
        silent: Some(if posts < FLOOR {
            "too_few_posts"
        } else {
            "no_model"
        }),
        explained: 0.0,
        base: 0.0,
        spread: [0.0; 3],
        knobs: Vec::new(),
    }
}

/// Le banc de `network` sous `fit` ; rien si le modèle n'a pas de post
/// de ce réseau.
fn told(fit: &Fit<'_>, network: &str, posts: usize) -> Option<Bench> {
    let net = terms::net(fit, network)?;
    let (explained, spread) = residuals(&net)?;
    let mut knobs = choices::all(&net);
    levers::levers(&net, &mut knobs);
    let knobs = knobs
        .into_iter()
        .map(|steered| Knob {
            knob: steered.steer,
            levels: steered
                .choices
                .into_iter()
                .filter(|choice| choice.draftable)
                .map(|choice| Level {
                    mean: net.apply(&choice.weights),
                    ..choice.level
                })
                .collect(),
        })
        .collect();
    Some(Bench {
        network: network.to_owned(),
        posts,
        silent: None,
        explained,
        base: net.apply(&terms::base(&net)),
        spread,
        knobs,
    })
}

/// La part expliquée hors échantillon des posts du réseau, et les
/// déciles 1, 5 et 9 de leurs résidus « un post à la fois ».
fn residuals(net: &terms::Net<'_>) -> Option<(f64, [f64; 3])> {
    let (state, y) = (&net.fit.tuned.state, &net.fit.design.y);
    let mut out: Vec<f64> = (net.rows.iter())
        .map(|row| (y[*row] - state.fitted[*row]) / (1.0 - state.leverage[*row]).max(1e-6))
        .collect();
    let mean = net.rows.iter().map(|row| y[*row]).sum::<f64>() / as_f64(net.rows.len());
    let spread: f64 = net.rows.iter().map(|row| (y[*row] - mean).powi(2)).sum();
    let missed: f64 = out.iter().map(|r| r * r).sum();
    out.sort_by(f64::total_cmp);
    let at = |share| quantile(&out, share);
    let deciles = [at(0.1)?, at(0.5)?, at(0.9)?];
    Some((1.0 - missed / spread.max(f64::EPSILON), deciles))
}
