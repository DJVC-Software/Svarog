//! Un nombre JSON en fraction exacte : ce que le temps OTIO exige avant
//! qu'un instant existe.
//!
//! OTIO écrit un instant en `value / rate`, deux nombres que sa
//! bibliothèque tient en `double`. La forme qu'un fichier porte dépend donc
//! de qui l'a écrit : l'export de ce logiciel écrit des entiers
//! (`otio/time.rs`), et `opentimelineio` 0.18.1 réécrit les mêmes instants
//! en flottants — `"rate":25.0` — jusque sous
//! `--downgrade OTIO_CORE:0.14.0`. Un champ typé `u32` refuse alors le
//! premier instant du fichier : mesuré, c'est l'obstacle 4 de SV-117.
//!
//! D'où deux chemins et un seul résultat :
//!
//! - un entier JSON entre tel quel dans la fraction, `num / 1`. Aucun `f64`
//!   n'entre dans le calcul, si bien que 2⁵³ + 1 se lit lui-même et non son
//!   voisin (docs/INGENIERIE.md § 2.3) ;
//! - un flottant JSON passe par sa meilleure approximation rationnelle de
//!   dénominateur ≤ [`MAX_DENOMINATOR`], **puis par un contrôle
//!   d'aller-retour** : la fraction n'est retenue que si elle s'écrit
//!   exactement ce flottant-là. Les quatre cadences NTSC y reviennent,
//!   `24000/1001` et ses sœurs ; un nombre quelconque, non — et il est
//!   alors refusé, pas arrondi, un temps arrondi déplaçant un plan sans le
//!   dire (ADR 0003).
//!
//! La fraction dyadique exacte de `23.976023976023978` a pour dénominateur
//! 281 474 976 710 656, hors `u32` : une conversion exacte au sens strict
//! est impossible, et seul ce couple approximation + contrôle tient.

use serde_json::Number;

use crate::error::Error;

/// Le plus grand dénominateur qu'une fraction lue d'un flottant porte. Les
/// seules cadences non entières qu'OTIO écrit sont les NTSC, `n/1001` ;
/// au-delà, la fraction ne décrirait plus une cadence mais approcherait
/// n'importe quel nombre d'assez près pour que le contrôle d'aller-retour
/// laisse passer ce qui n'est pas un temps.
const MAX_DENOMINATOR: u32 = 1_001;

/// 2⁵³ : le dernier entier dont tous les prédécesseurs ont une écriture en
/// `f64`. Au-delà, un flottant ne nomme plus un entier mais l'intervalle
/// entre deux, et aucune fraction n'en est l'écriture exacte.
const EXACT_INTEGERS: f64 = 9_007_199_254_740_992.0;

/// Le nombre `number`, lu à l'endroit `at` du document, en fraction exacte
/// `(num, den)`, `den ≥ 1`.
///
/// # Errors
///
/// [`Error::OtioInexactTime`] si `number` est un flottant qu'aucune
/// fraction de dénominateur ≤ [`MAX_DENOMINATOR`] n'écrit exactement, ou
/// dont l'ordre de grandeur passe 2⁵³ — un entier de 256 bits, que
/// `serde_json` rend en flottant, est refusé là plutôt que perdu en
/// silence.
pub(super) fn fraction(number: &Number, at: &str) -> Result<(i64, u32), Error> {
    if let Some(whole) = number.as_i64() {
        return Ok((whole, 1));
    }
    // Ce qui n'est pas un entier signé est un flottant, ou un entier non
    // signé trop grand pour `i64` ; `as_f64` ne rend `None` qu'en précision
    // arbitraire, que ce crate n'active pas, et le `NaN` qui en sortirait
    // suit le refus de la ligne suivante.
    let value = number.as_f64().unwrap_or(f64::NAN);
    let refusal = || Error::OtioInexactTime {
        at: at.to_owned(),
        number: value,
    };
    // L'infini est pris par la borne ; un `NaN`, qui ne satisfait aucune
    // comparaison, est nommé plutôt que laissé à l'ordre partiel.
    if value.is_nan() || value.abs() >= EXACT_INTEGERS {
        return Err(refusal());
    }
    let (num, den) = approximate(value).ok_or_else(refusal)?;
    if !writes(num, den, value) {
        return Err(refusal());
    }
    Ok((num, den))
}

/// La meilleure fraction de dénominateur ≤ [`MAX_DENOMINATOR`] qui approche
/// `value`, par développement en fraction continue : les réduites d'un
/// nombre sont ses meilleures approximations rationnelles, et toute
/// fraction `p/q` telle que `|value − p/q| < 1/2q²` en est une. À
/// `q ≤ 1001` cette borne vaut 5 × 10⁻⁷, très au-delà du demi-ULP qui
/// sépare `value` de la fraction dont il est l'arrondi : si une fraction de
/// ce dénominateur s'écrit `value`, c'est celle que rend cette fonction.
///
/// `None` si la fraction ne tient pas dans `i64 / u32`, ce qu'un `value`
/// déjà borné par 2⁵³ ne produit pas — `|num| ≤ 2⁵³ × 1001` — mais qui se
/// vérifie plutôt que de rester tacite.
fn approximate(value: f64) -> Option<(i64, u32)> {
    // Les deux dernières réduites, amorcées à 0/1 et 1/0 : la première
    // itération rend ⌊value⌋/1.
    let (mut before, mut last) = ((0i128, 1i128), (1i128, 0i128));
    let mut rest = value.abs();
    let mut best = (0i128, 1i128);
    while let Some(term) = next_term(rest) {
        let next = (term * last.0 + before.0, term * last.1 + before.1);
        if next.1 > i128::from(MAX_DENOMINATOR) {
            break;
        }
        best = next;
        (before, last) = (last, next);
        let fraction = rest.fract();
        // `rest` ne descend jamais sous zéro : le reste est nul, et le
        // développement fini, ou son inverse est le terme suivant.
        if fraction <= 0.0 {
            break;
        }
        rest = 1.0 / fraction;
    }
    let num = if value < 0.0 { -best.0 } else { best.0 };
    Some((i64::try_from(num).ok()?, u32::try_from(best.1).ok()?))
}

/// Le terme entier du développement, quand il a une écriture exacte.
/// Au-delà de 2⁵³, le dénominateur qu'il produirait passe de toute façon la
/// borne ; `None` arrête le développement, et arrête aussi celui d'un
/// `rest` infini — l'inverse d'un reste dénormal — ou d'un `NaN`.
#[allow(clippy::cast_possible_truncation)]
fn next_term(rest: f64) -> Option<i128> {
    let whole = rest.floor();
    (0.0..=EXACT_INTEGERS)
        .contains(&whole)
        .then_some(whole as i128)
}

/// La fraction `num/den` s'écrit-elle exactement `value` ?
///
/// Les deux bornes sont ce qui rend la question posable : `den ≤ 1001` et
/// `|num| ≤ 2⁵³` ont chacun une écriture exacte en `f64`, donc le quotient
/// est correctement arrondi et l'égalité est bien celle des deux nombres,
/// non un hasard d'arrondi du numérateur.
#[allow(clippy::cast_precision_loss, clippy::float_cmp)]
fn writes(num: i64, den: u32, value: f64) -> bool {
    num.unsigned_abs() <= 1 << 53 && num as f64 / f64::from(den) == value
}

#[cfg(test)]
mod tests;
