//! Les chiffres d'une période jour par jour (SV-425), pour les graphiques
//! de la Vue d'ensemble : le total et chaque compte, et les posts les plus
//! vus.
//!
//! **Des jours civils, à l'heure de Paris**, comme le site les découpe pour
//! dessiner sa courbe : la période est faite des derniers jours du
//! calendrier, celui de la relève compris, et non des jours de 24 h
//! glissants du tableau (`board.rs`). Les deux comptes diffèrent au plus
//! d'une fraction du premier jour ; une courbe aux dates rondes vaut cet
//! écart.

use super::board::Period;
use super::harvest::Harvest;
use super::paris::{self, Civil};
use super::survey::{Post, Survey};

/// Une demi-journée, en secondes : de minuit à Paris, elle mène au jour
/// même en UTC, quelle que soit l'heure d'été.
const NOON: i64 = 12 * 3_600;
/// Une journée, en secondes.
const DAY: i64 = 24 * 3_600;

/// Un jour du calendrier, à Paris.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct Day {
    /// Son début, minuit à Paris, en secondes depuis l'époque Unix.
    pub start: i64,
    /// Sa date ; l'heure et la minute valent zéro.
    pub date: Civil,
    /// Son jour de la semaine, de 0 (dimanche) à 6 (samedi).
    pub weekday: u8,
}

/// Les chiffres d'une période, jour par jour : un jour sans post vaut
/// zéro.
#[derive(Clone, Debug, PartialEq)]
pub(crate) struct Daily {
    pub days: Vec<Day>,
    /// Ce que tous les comptes ont récolté, jour par jour.
    pub total: Vec<Harvest>,
    /// Ce que chaque compte a récolté, jour par jour, dans l'ordre des
    /// comptes de la relève.
    pub accounts: Vec<Vec<Harvest>>,
}

/// Ce qu'un graphique mesure.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub(crate) enum Measure {
    #[default]
    Views,
    Reactions,
    Comments,
    Shares,
    /// La part des vues qui a réagi, en pourcentage.
    Engagement,
}

impl Measure {
    /// La valeur de `harvest` sur cette mesure.
    pub(crate) fn of(self, harvest: &Harvest) -> f64 {
        match self {
            Self::Views => harvest.views,
            Self::Reactions => harvest.reactions,
            Self::Comments => harvest.comments,
            Self::Shares => harvest.shares,
            Self::Engagement => harvest.engagement(),
        }
    }
}

/// Les chiffres de `period` jour par jour, tirés de `survey`, jusqu'à
/// l'heure de la relève.
pub(crate) fn daily(survey: &Survey, period: Period) -> Daily {
    let days = days(survey.at, period.days());
    let blank = vec![Harvest::default(); days.len()];
    let mut total = blank.clone();
    let mut accounts = vec![blank; survey.accounts.len()];
    for post in &survey.posts {
        let Some(index) = slot(&days, survey.at, post.at) else {
            continue;
        };
        let owner = survey.accounts.iter().position(|a| a.id == post.account);
        if let Some(line) = owner.and_then(|owner| accounts.get_mut(owner)) {
            line[index].add(&post.harvest);
        }
        total[index].add(&post.harvest);
    }
    Daily {
        days,
        total,
        accounts,
    }
}

/// Les `count` posts de `period` les plus vus, du plus vu au moins vu ; à
/// égalité, le plus récent d'abord.
pub(crate) fn best(survey: &Survey, period: Period, count: usize) -> Vec<&Post> {
    let days = days(survey.at, period.days());
    let mut posts: Vec<&Post> = survey
        .posts
        .iter()
        .filter(|post| slot(&days, survey.at, post.at).is_some())
        .collect();
    posts.sort_by(|a, b| {
        b.harvest
            .views
            .total_cmp(&a.harvest.views)
            .then_with(|| b.at.cmp(&a.at))
    });
    posts.truncate(count);
    posts
}

/// Ce que `days` récoltent ensemble.
pub(crate) fn sum(days: &[Harvest]) -> Harvest {
    let mut sum = Harvest::default();
    for day in days {
        sum.add(day);
    }
    sum
}

/// Le jour, à Paris, de l'instant `at`.
pub(crate) fn day_of(at: i64) -> Day {
    day_from(paris::to_paris(at))
}

/// Les `count` derniers jours du calendrier à Paris, celui de `at`
/// compris, du plus ancien au plus récent.
fn days(at: i64, count: i64) -> Vec<Day> {
    let today = paris::to_paris(at);
    (0..count)
        .rev()
        // Un jour hors du mois se compte quand même : l'instant d'une
        // date civile est linéaire en son jour.
        .map(|back| {
            day_from(Civil {
                day: today.day - back,
                ..today
            })
        })
        .collect()
}

/// Le jour de la date de `civil`, son heure ignorée.
fn day_from(civil: Civil) -> Day {
    let start = paris::from_paris(Civil {
        hour: 0,
        minute: 0,
        ..civil
    });
    let date = Civil {
        hour: 0,
        minute: 0,
        ..paris::to_paris(start + NOON)
    };
    let weekday = ((start + NOON).div_euclid(DAY) + 4).rem_euclid(7);
    Day {
        start,
        date,
        weekday: u8::try_from(weekday).unwrap_or_default(),
    }
}

/// Le rang, dans `days`, du jour de l'instant `at` ; aucun s'il tombe avant
/// le premier jour ou après `end`, l'heure de la relève.
fn slot(days: &[Day], end: i64, at: i64) -> Option<usize> {
    if at > end {
        return None;
    }
    days.partition_point(|day| day.start <= at).checked_sub(1)
}
