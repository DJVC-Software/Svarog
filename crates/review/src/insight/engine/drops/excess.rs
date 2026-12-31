//! L'excès de départ après un geste, sur un post (SV-464) : la médiane,
//! en log, des départs de la seconde qui suit chaque geste de ce genre
//! rapportés à la pente attendue, moins la même médiane sur les secondes
//! sans aucun geste.
//!
//! **Le post est son propre témoin.** Ce qui fait partir plus ou moins
//! ses spectateurs partout (le sujet, le compte, l'heure, la durée) se
//! retrouve des deux côtés et s'annule ; la pente attendue retire la
//! descente propre à chaque endroit de la vidéo. Comparer à ses secondes
//! sans geste, et non à la pente seule, retire aussi le biais de la
//! médiane, plus basse que les départs qu'elle résume.
//!
//! **Sur les secondes de la courbe, sans interpoler.** Une courbe n'a
//! qu'un point par seconde : la seconde qui suit un geste en `t` recouvre
//! deux secondes de la courbe. Le geste prend celle qu'elle recouvre le
//! plus ; il **touche** les deux. Interpoler entre les points étalait son
//! départ sur la seconde d'après (mesuré : une coupe qui fait partir
//! faisait retenir les titres tombés juste après elle, ×1,3).
//!
//! **Un geste seul** : une seconde qu'un geste d'un autre genre touche
//! aussi (une coupe sur un changement de musique) n'entre pas, pour que
//! l'excès d'un genre ne soit pas celui d'un autre ; une seconde sans
//! geste n'est touchée par aucun.

use svarog_timeline::MomentKind;

use super::super::stats::{as_f64, median};
use super::hazard::{departure, expected, inside, range};

/// Les secondes sans geste qu'il faut au moins à un post.
const CLEAN: usize = 3;
/// Ajouté aux départs avant le log : deux dixièmes de point par seconde,
/// pour qu'une seconde sans départ ne vaille pas moins l'infini.
const SMOOTH: f64 = 0.002;

/// L'excès, en log, des départs après les gestes `kind` de la courbe
/// `curve` face à ses secondes sans geste ; rien sans geste de ce genre
/// seul, ou sans trois secondes sans geste.
pub(super) fn excess(
    curve: &[f64],
    moments: &[(f64, MomentKind)],
    kind: MomentKind,
) -> Option<f64> {
    let after: Vec<f64> = (moments.iter())
        .filter(|(_, found)| *found == kind)
        .map(|(at, _)| (at + 0.5).floor())
        .filter(|second| inside(curve, *second))
        .filter(|second| alone(moments, *second, kind))
        .filter_map(|second| lift(curve, second))
        .collect();
    let clean: Vec<f64> = range(curve)?
        .map(as_f64)
        .filter(|second| moments.iter().all(|(at, _)| !touches(*at, *second)))
        .filter_map(|second| lift(curve, second))
        .collect();
    if after.is_empty() || clean.len() < CLEAN {
        return None;
    }
    Some(median(&after)? - median(&clean)?)
}

/// Vrai si la seconde qui suit un geste en `at` recouvre la seconde
/// `second` de la courbe.
fn touches(at: f64, second: f64) -> bool {
    at < second + 1.0 && at + 1.0 > second
}

/// Vrai si aucun geste d'un autre genre que `kind` ne touche `second`.
fn alone(moments: &[(f64, MomentKind)], second: f64, kind: MomentKind) -> bool {
    (moments.iter())
        .filter(|(_, other)| *other != kind)
        .all(|(at, _)| !touches(*at, second))
}

/// Le départ de la seconde `second`, en log, face à la pente attendue.
fn lift(curve: &[f64], second: f64) -> Option<f64> {
    let left = departure(curve, second)?;
    let slope = expected(curve, second)?;
    Some(((left + SMOOTH) / (slope + SMOOTH)).ln())
}
