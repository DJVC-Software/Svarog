//! Ce qui marche maintenant (SV-436) : les 14 derniers jours contre les
//! 60 d'avant. Pour chaque format, sujet, accroche, heure et jour, la
//! performance relative des posts récents qui l'ont, face à celle des
//! posts d'avant qui l'avaient ; inscrit au même registre des fausses
//! découvertes que les constats (SV-457).

use std::collections::BTreeSet;

use super::evidence::{Ratio, ratio};
use super::fdr::Ledger;
use super::sample::{Factor, Sample, Trait};
use super::sides::PROOF;
use super::stats::seed;
use super::verdict::{Word, word};

const DAY: i64 = 86_400;
/// La fenêtre récente.
pub(crate) const RECENT: i64 = 14 * DAY;
/// La fenêtre d'avant, qui la suit en remontant.
pub(crate) const BEFORE: i64 = 60 * DAY;
/// Les facteurs suivis dans le temps.
const FOLLOWED: [Factor; 7] = [
    Factor::Format,
    Factor::Topic,
    Factor::Hook,
    Factor::Hour,
    Factor::Weekday,
    Factor::Duration,
    Factor::Tone,
];

/// Un niveau suivi dans le temps.
#[derive(Clone, Debug, PartialEq)]
pub(crate) struct Trend {
    pub found: Trait,
    /// Les posts récents qui l'ont, et ceux d'avant.
    pub recent: usize,
    pub before: usize,
    /// Le rapport récent ÷ avant, s'il a assez de posts de chaque côté.
    pub ratio: Option<Ratio>,
    /// Sa place au registre, s'il a été testé.
    pub place: Option<usize>,
    /// Son mot, une fois le registre jugé : rien s'il ne tient pas.
    pub word: Option<Word>,
}

impl Trend {
    /// Vrai si le registre retient l'écart et qu'il dépasse 15 %.
    pub(crate) fn holds(&self) -> bool {
        self.word.is_some_and(|word| word > Word::Hint)
    }
}

/// Les niveaux suivis entre les deux fenêtres qui finissent à `now`, leurs
/// écarts inscrits à `ledger`.
pub(crate) fn trends(samples: &[Sample], now: i64, ledger: &mut Ledger) -> Vec<Trend> {
    let recent: Vec<&Sample> = window(samples, now - RECENT, now);
    let before: Vec<&Sample> = window(samples, now - RECENT - BEFORE, now - RECENT);
    let levels: BTreeSet<&Trait> = recent
        .iter()
        .chain(&before)
        .flat_map(|sample| &sample.traits)
        .filter(|found| FOLLOWED.contains(&found.factor))
        .collect();
    levels
        .into_iter()
        .map(|found| {
            let pick = |side: &[&Sample]| -> Vec<f64> {
                side.iter()
                    .filter(|sample| sample.has(found.factor, &found.level))
                    .filter_map(|sample| sample.relative)
                    .collect()
            };
            let (now, then) = (pick(&recent), pick(&before));
            let proven = now.len() >= PROOF && then.len() >= PROOF;
            let named = format!("maintenant{:?}{}", found.factor, found.level);
            let ratio = proven.then(|| ratio(&now, &then, seed(&named))).flatten();
            Trend {
                found: found.clone(),
                recent: now.len(),
                before: then.len(),
                ratio,
                place: ratio.map(|ratio| ledger.test(ratio.p, Vec::new())),
                word: None,
            }
        })
        .collect()
}

/// Juge `trends` selon `verdicts`, puis les range : ceux qui tiennent
/// d'abord, les plus forts en tête.
pub(crate) fn judge(trends: &mut [Trend], verdicts: &[bool]) {
    for trend in trends.iter_mut() {
        let retained = trend
            .place
            .is_some_and(|place| verdicts.get(place).copied().unwrap_or(false));
        trend.word = trend
            .ratio
            .filter(|ratio| retained && ratio.meaningful())
            .and_then(|ratio| word(&ratio, true))
            .filter(|said| *said >= Word::Likely);
    }
    let strength = |trend: &Trend| {
        let effect = trend.ratio.map_or(1.0, |ratio| ratio.effect);
        (trend.holds(), effect.max(1e-6).ln().abs())
    };
    trends.sort_by(|a, b| {
        let (a, b) = (strength(a), strength(b));
        b.0.cmp(&a.0).then_with(|| b.1.total_cmp(&a.1))
    });
}

/// Les posts publiés dans `]from, to]` qui ont une performance relative :
/// un post publié à l'instant de la relève est récent.
fn window(samples: &[Sample], from: i64, to: i64) -> Vec<&Sample> {
    samples
        .iter()
        .filter(|sample| sample.at > from && sample.at <= to && sample.relative.is_some())
        .collect()
}
