//! La machine à écrire (SV-427) : le texte découpé en morceaux, chacun
//! son début du texte et sa fenêtre de temps.
//!
//! `drawtext` ne montre pas une part de son texte selon `t` sans
//! l'expansion, que les calques refusent (`text.rs`) : chaque étape est
//! donc un nœud à elle, visible le temps de l'étape. Au plus
//! [`STEPS`] étapes par geste : au-delà, plusieurs caractères paraissent
//! ensemble, et le graphe reste de taille bornée quel que soit le texte.
//!
//! Les bornes se calculent en microsecondes entières, la base de
//! `time.rs` ; un calque immobile garde son morceau unique et son
//! `enable` d'avant à l'octet.

use svarog_timeline::{AnimationKind, TextLayer, TimeRange, Timecode};

use crate::domain::Error;

use super::super::time::{MICROS_PER_SECOND, seconds};

/// Le plus d'étapes qu'un geste de machine à écrire écrit.
const STEPS: usize = 24;

/// Un début du texte et quand il se dessine.
#[derive(Debug, PartialEq, Eq)]
pub(super) struct Piece {
    /// Le texte dessiné.
    pub(super) text: String,
    /// L'expression `enable` du nœud.
    pub(super) enable: String,
    /// Les bornes de cet `enable`, en microsecondes du flux rendu : ce
    /// qu'une image du geste croise (`frames.rs`).
    pub(super) span: (i64, i64),
}

/// Les morceaux de `layer`, visible pendant `when` dans le flux rendu, ses
/// propres bornes étant `own`.
///
/// # Errors
///
/// [`Error::TimeOverflow`] si une borne ne s'écrit pas en microsecondes.
pub(super) fn pieces(
    layer: &TextLayer,
    own: TimeRange,
    when: TimeRange,
) -> Result<Vec<Piece>, Error> {
    let shown = visible(when)?;
    let seen = (micros(when.start())?, micros(when.end())?);
    let typing = |side: Option<svarog_timeline::Animation>| {
        side.filter(|animation| animation.kind == AnimationKind::Typewriter)
    };
    let (entrance, exit) = (typing(layer.motion.entrance), typing(layer.motion.exit));
    if entrance.is_none() && exit.is_none() {
        return Ok(vec![Piece {
            text: layer.content().to_owned(),
            enable: shown,
            span: seen,
        }]);
    }
    let chars: Vec<char> = layer.content().chars().collect();
    let start = micros(own.start())?;
    let end = micros(own.end())?;
    let typed_in = entrance.map_or(Ok(0), |animation| micros(animation.duration()))?;
    let typed_out = exit.map_or(Ok(0), |animation| micros(animation.duration()))?;
    let mut pieces = Vec::new();
    steps(&chars, (start, typed_in), false, &mut pieces);
    let whole = (start + typed_in, end - typed_out);
    if whole.0 < whole.1 {
        pieces.push((chars.len(), whole.0, whole.1));
    }
    steps(&chars, (end - typed_out, typed_out), true, &mut pieces);
    pieces
        .into_iter()
        .filter(|(count, from, to)| *count > 0 && from < to)
        .map(|(count, from, to)| {
            let text: String = chars.iter().take(count).collect();
            let window = format!("gte(t,{})*lt(t,{})", written(from)?, written(to)?);
            Ok(Piece {
                text,
                enable: format!("{shown}*{window}"),
                span: (from.max(seen.0), to.min(seen.1)),
            })
        })
        .collect()
}

/// Les étapes d'un geste de `span` microsecondes à partir de `from`, en
/// (caractères montrés, début, fin) ; à rebours pour une sortie.
fn steps(
    chars: &[char],
    (from, span): (i64, i64),
    backwards: bool,
    out: &mut Vec<(usize, i64, i64)>,
) {
    if span == 0 || chars.is_empty() {
        return;
    }
    let count = chars.len().min(STEPS);
    let total = i64::try_from(count).unwrap_or(1);
    for step in 0..count {
        let rank = i64::try_from(step).unwrap_or(0);
        let begin = from + span * rank / total;
        let finish = from + span * (rank + 1) / total;
        let shown_steps = if backwards { count - step } else { step + 1 };
        let shown = chars.len() * shown_steps / count;
        out.push((shown, begin, finish));
    }
}

/// L'intervalle de visibilité, demi-ouvert comme celui du calque.
pub(super) fn visible(range: TimeRange) -> Result<String, Error> {
    let (start, end) = (seconds(range.start())?, seconds(range.end())?);
    Ok(format!("gte(t,{start})*lt(t,{end})"))
}

/// `time` en microsecondes entières.
pub(super) fn micros(time: Timecode) -> Result<i64, Error> {
    Ok(time
        .rescale_round(MICROS_PER_SECOND)
        .map_err(super::super::overflow)?
        .num())
}

/// `micros` microsecondes en secondes écrites.
pub(super) fn written(micros: i64) -> Result<String, Error> {
    let time = Timecode::new(micros, MICROS_PER_SECOND.get()).map_err(super::super::overflow)?;
    seconds(time)
}

#[cfg(test)]
mod tests;
