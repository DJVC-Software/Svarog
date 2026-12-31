//! La matrice du modèle (SV-458) : une colonne par niveau de facteur, par
//! mois, par groupe de la mise en commun partielle et par interaction
//! déclarée ; une ligne par post qui a sa performance relative. Toutes
//! les colonnes sont des indicatrices : une ligne est la liste de ses
//! colonnes à 1, et `XᵀX` se compte au lieu de se multiplier.
//!
//! **Pas de niveau de référence** : chaque niveau d'un facteur a sa
//! colonne, et les posts qui n'en portent aucun (facteur inconnu, ou
//! niveau trop rare) ont la leur, cachée. Rétrécis ensemble, les niveaux
//! ne dépendent pas de celui qu'on aurait pris pour zéro.

use std::collections::{BTreeMap, BTreeSet};

use super::groups;
use crate::insight::engine::sample::{Factor, Sample, Trait};
use crate::insight::engine::sides::PROOF;

/// Les facteurs du modèle, dans l'ordre où leurs pénalités se règlent.
/// Ce que les spectateurs ont fait du post (`Factor::outcome`) n'y est
/// pas : c'est une conséquence des vues, pas une cause possible.
pub(crate) const FACTORS: [Factor; 22] = [
    Factor::Duration,
    Factor::Cuts,
    Factor::Subtitles,
    Factor::Music,
    Factor::OpeningText,
    Factor::OpeningVoice,
    Factor::OpeningCut,
    Factor::Hook,
    Factor::Format,
    Factor::Tone,
    Factor::Cta,
    Factor::Structure,
    Factor::Topic,
    Factor::Series,
    Factor::Media,
    Factor::Length,
    Factor::HashtagCount,
    Factor::Weekday,
    Factor::Hour,
    Factor::Slot,
    Factor::Hashtag,
    Factor::Word,
];
/// Les mots et hashtags gardés, les plus fréquents : les autres sont trop
/// rares pour peser, et chacun coûte une colonne.
const MANY: usize = 20;
/// Au-delà, `ln(performance relative)` est bornée : un post ×40 ne
/// fabrique pas à lui seul un effet.
const BOUND: f64 = 20.0;

/// Où la mise en commun partielle range un post.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub(crate) enum Tier {
    Niche,
    Network,
    Account,
}

/// La pénalité d'une colonne : une par famille de facteurs, une pour les
/// mois, une par niveau de la mise en commun, et les interactions, liées
/// à leur facteur.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub(crate) enum Class {
    /// L'ordonnée à l'origine, libre.
    Free,
    Main(Factor),
    Period,
    Pool(Tier),
    Cross(Factor),
}

/// Ce qu'une colonne dit.
#[derive(Clone, Debug, PartialEq)]
pub(crate) enum Role {
    Intercept,
    /// Un niveau, dont l'effet se rapporte.
    Level(Trait),
    /// Les posts qui connaissent le facteur à un niveau trop rare.
    Rare(Factor),
    /// Les posts qui ne connaissent pas le facteur.
    Absent(Factor),
    Month(String),
    /// L'écart d'un groupe : sur tout, ou sur un niveau (`of`).
    Group {
        tier: Tier,
        group: String,
        of: Option<Trait>,
    },
    /// L'écart d'un niveau sur un réseau, interaction déclarée.
    Cross {
        network: String,
        of: Trait,
    },
}

/// Une colonne et le nombre de posts où elle vaut 1.
#[derive(Clone, Debug, PartialEq)]
pub(crate) struct Column {
    pub class: Class,
    pub role: Role,
    pub posts: usize,
}

/// La matrice, ses colonnes et ce qu'elle explique.
#[derive(Clone, Debug, Default, PartialEq)]
pub(crate) struct Design {
    pub columns: Vec<Column>,
    /// Pour chaque post modélisé, ses colonnes à 1, croissantes.
    pub rows: Vec<Vec<usize>>,
    /// `ln(performance relative)`, bornée.
    pub y: Vec<f64>,
    /// La place de chaque post modélisé dans les posts de l'analyse.
    pub samples: Vec<usize>,
    /// Les posts de chaque colonne, pour qu'un doublon ne s'ajoute pas.
    seen: BTreeSet<Vec<usize>>,
}

impl Design {
    /// Ajoute une colonne sur les posts `members` (places dans `rows`) ;
    /// rien si elle est vide, pleine, ou déjà là : elle ne dirait rien de
    /// plus.
    pub(crate) fn add(&mut self, class: Class, role: Role, members: Vec<usize>) -> bool {
        let full = members.len() == self.rows.len() && class != Class::Free;
        if members.is_empty() || full || self.seen.contains(&members) {
            return false;
        }
        let column = self.columns.len();
        for member in &members {
            if let Some(row) = self.rows.get_mut(*member) {
                row.push(column);
            }
        }
        self.columns.push(Column {
            class,
            role,
            posts: members.len(),
        });
        self.seen.insert(members);
        true
    }
}

/// La matrice des posts de `samples` qui ont leur performance relative ;
/// rien s'il n'y en a pas.
pub(crate) fn design(samples: &[Sample]) -> Option<Design> {
    let mut design = Design::default();
    for (place, sample) in samples.iter().enumerate() {
        if let Some(relative) = sample.relative.filter(|r| *r > 0.0) {
            design.samples.push(place);
            design.y.push(relative.ln().clamp(-BOUND.ln(), BOUND.ln()));
            design.rows.push(Vec::new());
        }
    }
    if design.rows.is_empty() {
        return None;
    }
    let modeled: Vec<&Sample> = design.samples.iter().map(|at| &samples[*at]).collect();
    let everyone = (0..modeled.len()).collect();
    design.add(Class::Free, Role::Intercept, everyone);
    for factor in FACTORS {
        main(&mut design, &modeled, factor);
    }
    groups::period(&mut design, &modeled);
    groups::pool(&mut design, &modeled);
    Some(design)
}

/// Les colonnes d'un facteur : ses niveaux assez portés, puis les posts
/// qui n'en portent aucun.
fn main(design: &mut Design, modeled: &[&Sample], factor: Factor) {
    let class = Class::Main(factor);
    let knowing = modeled.iter().filter(|s| s.knows(factor)).count();
    let mut placed = vec![false; modeled.len()];
    let mut any = false;
    for level in frequent(modeled, factor) {
        let members: Vec<usize> = (0..modeled.len())
            .filter(|at| modeled[*at].has(factor, &level.level))
            .collect();
        let other = if factor.many() {
            modeled.len()
        } else {
            knowing
        };
        if members.len() < PROOF || other - members.len() < PROOF {
            continue;
        }
        for member in &members {
            placed[*member] = true;
        }
        any |= design.add(class, Role::Level(level), members);
    }
    if factor.many() || !any {
        return;
    }
    let rest = |known: bool| -> Vec<usize> {
        (0..modeled.len())
            .filter(|at| !placed[*at] && modeled[*at].knows(factor) == known)
            .collect()
    };
    design.add(class, Role::Rare(factor), rest(true));
    design.add(class, Role::Absent(factor), rest(false));
}

/// Les niveaux de `factor` portés par au moins [`PROOF`] posts, les plus
/// portés d'abord ; [`MANY`] au plus pour les mots et hashtags.
fn frequent(modeled: &[&Sample], factor: Factor) -> Vec<Trait> {
    let mut counted: BTreeMap<&Trait, usize> = BTreeMap::new();
    for sample in modeled {
        for found in sample.traits.iter().filter(|t| t.factor == factor) {
            *counted.entry(found).or_default() += 1;
        }
    }
    let mut levels: Vec<(&Trait, usize)> =
        counted.into_iter().filter(|(_, n)| *n >= PROOF).collect();
    levels.sort_by(|a, b| b.1.cmp(&a.1).then_with(|| a.0.cmp(b.0)));
    let most = if factor.many() { MANY } else { usize::MAX };
    levels
        .into_iter()
        .take(most)
        .map(|(found, _)| found.clone())
        .collect()
}
