//! Le tableau de la Vue d'ensemble (SV-370), repris de l'accueil du site :
//! les totaux de la période, et le classement des comptes.
//!
//! La période se compte depuis l'heure de la relève, en jours de 24 h
//! glissants, et se compare à celle d'avant, de même durée : c'est la
//! tendance. Le site découpe ses jours à minuit, heure de Paris, pour
//! dessiner une courbe par jour ; l'onglet n'en dessine pas, et les jours
//! glissants n'ont besoin d'aucun fuseau.

use std::collections::HashMap;

use super::harvest::Harvest;
use super::rank;
use super::survey::{Account, Survey};

/// Une journée, en secondes.
const DAY: i64 = 24 * 60 * 60;

/// La période du tableau.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub(crate) enum Period {
    Week,
    #[default]
    Month,
}

impl Period {
    /// Sa durée, en jours.
    pub(crate) const fn days(self) -> i64 {
        match self {
            Self::Week => 7,
            Self::Month => 30,
        }
    }

    /// Ce que la relève doit couvrir, en secondes avant son heure :
    /// quatre-vingt-dix jours. Deux fois la plus longue période en donne
    /// la tendance ; l'Analyse (SV-436) compare les 14 derniers jours aux
    /// 60 d'avant, et l'histoire d'un post se garde 90 jours (SV-435).
    pub(crate) const fn depth() -> i64 {
        90 * DAY
    }
}

/// Une ligne du classement.
#[derive(Clone, Debug, PartialEq)]
pub(crate) struct Line {
    pub account: Account,
    pub harvest: Harvest,
    /// 100 est le compte médian de son réseau.
    pub score: f64,
    /// L'évolution des vues par post sur la période d'avant, en
    /// pourcentage ; aucune si l'une des deux n'a pas de post.
    pub trend: Option<f64>,
}

impl Line {
    /// Un compte sans post, puis un compte déconnecté, ferment la liste.
    pub(crate) const fn rank(&self) -> u8 {
        if self.account.disconnected {
            2
        } else if self.harvest.posts == 0 {
            1
        } else {
            0
        }
    }
}

/// Le tableau d'une période.
#[derive(Clone, Debug, PartialEq)]
pub(crate) struct Board {
    pub period: Period,
    pub total: Harvest,
    pub lines: Vec<Line>,
}

/// Le tableau de `period`, tiré de `survey`, jusqu'à l'heure de la relève.
pub(crate) fn compute(survey: &Survey, period: Period) -> Board {
    let (current, previous) = harvests(survey, period.days() * DAY);
    let mut total = Harvest::default();
    let mut lines: Vec<Line> = survey
        .accounts
        .iter()
        .map(|account| {
            let id = account.id.as_str();
            let harvest = current.get(id).copied().unwrap_or_default();
            total.add(&harvest);
            let before = previous.get(id).copied().unwrap_or_default();
            Line {
                account: account.clone(),
                harvest,
                score: 0.0,
                trend: rank::trend(&harvest, &before),
            }
        })
        .collect();
    rank::score(&mut lines);
    rank::order(&mut lines);
    Board {
        period,
        total,
        lines,
    }
}

/// Ce que chaque compte a récolté pendant les `span` secondes avant la
/// relève, puis pendant les `span` d'avant.
fn harvests(survey: &Survey, span: i64) -> (HashMap<&str, Harvest>, HashMap<&str, Harvest>) {
    let start = survey.at - span;
    let mut current: HashMap<&str, Harvest> = HashMap::new();
    let mut previous: HashMap<&str, Harvest> = HashMap::new();
    for post in &survey.posts {
        let bucket = if post.at >= start {
            &mut current
        } else if post.at >= start - span {
            &mut previous
        } else {
            continue;
        };
        bucket
            .entry(post.account.as_str())
            .or_default()
            .add(&post.harvest);
    }
    (current, previous)
}
