//! Dire l'incertitude (SV-457) : un mot fixé par la probabilité que
//! l'effet soit du bon côté de ×1, jamais improvisé, et ce qu'un post seul
//! peut faire, en fréquences naturelles (« 8 fois sur 10, entre ×0,6 et
//! ×2,4 »). Un effet moyen n'est pas une promesse pour le prochain post
//! (Hofman, Goldstein et Hullman, CHI 2020).

use super::evidence::Ratio;
use super::stats::as_f64;

/// À partir de là, une piste : montrée dans le rapport, jamais conseillée.
const HINT: f64 = 0.80;
/// À partir de là, probable.
const LIKELY: f64 = 0.90;
/// À partir de là, solide : l'intervalle à 95 % n'englobe pas ×1.
const SOLID: f64 = 0.975;
/// Les posts sur dix que l'intervalle de prédiction couvre.
pub(crate) const OUT_OF_TEN: usize = 8;

/// Le mot d'un écart, du plus faible au plus sûr.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub(crate) enum Word {
    Hint,
    Likely,
    Solid,
}

impl Word {
    /// Le mot tel que l'écran le dit.
    pub(crate) const fn name(self) -> &'static str {
        match self {
            Self::Hint => "piste",
            Self::Likely => "probable",
            Self::Solid => "solide",
        }
    }
}

/// Le mot de `ratio` ; rien sous le seuil de la piste. Un écart que le
/// contrôle des fausses découvertes n'a pas retenu n'est, au mieux,
/// qu'une piste : il a pu sortir parmi des centaines par hasard.
pub(crate) fn word(ratio: &Ratio, retained: bool) -> Option<Word> {
    let certainty = ratio.certainty();
    let word = if certainty >= SOLID {
        Word::Solid
    } else if certainty >= LIKELY {
        Word::Likely
    } else if certainty >= HINT {
        Word::Hint
    } else {
        return None;
    };
    Some(if retained { word } else { Word::Hint })
}

/// Ce que font, 8 fois sur 10, les posts d'un niveau : leurs déciles de
/// performance relative.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) struct Spread {
    pub low: f64,
    pub high: f64,
}

/// L'intervalle de prédiction de `values` ; rien sans valeur.
pub(crate) fn spread(values: &[f64]) -> Option<Spread> {
    let mut sorted = values.to_vec();
    sorted.sort_by(f64::total_cmp);
    let tail = (1.0 - as_f64(OUT_OF_TEN) / 10.0) / 2.0;
    Some(Spread {
        low: quantile(&sorted, tail)?,
        high: quantile(&sorted, 1.0 - tail)?,
    })
}

/// Le quantile `share` (entre 0 et 1) de `values` déjà triées, interpolé
/// entre les deux rangs qui l'encadrent ; rien si elles sont vides.
pub(crate) fn quantile(sorted: &[f64], share: f64) -> Option<f64> {
    let last = sorted.len().checked_sub(1)?;
    let place = share.clamp(0.0, 1.0) * as_f64(last);
    // `place` est dans [0, last] : la conversion ne perd rien d'utile.
    #[expect(
        clippy::cast_possible_truncation,
        clippy::cast_sign_loss,
        reason = "place est positif et borné par le nombre de valeurs"
    )]
    let below = place.floor() as usize;
    let low = *sorted.get(below)?;
    let high = *sorted.get((below + 1).min(last))?;
    Some(low + (high - low) * (place - place.floor()))
}
