//! L'intervalle et la confiance de chaque mot attendu, d'après son
//! appariement.
//!
//! Un mot apparié à l'identique prend l'intervalle et la confiance du mot
//! reconnu. Un mot substitué prend l'intervalle du mot reconnu en face —
//! c'est là qu'il est dit — mais une confiance nulle : la transcription ne
//! le confirme pas. Un mot manquant prend aussi une confiance nulle, et un
//! intervalle déduit de ses voisins placés :
//!
//! - une suite de `k` mots manquants se partage à parts égales l'écart entre
//!   la fin du voisin placé qui la précède et le début de celui qui la suit ;
//! - sans voisin avant, l'écart s'ouvre au début de la transcription ; sans
//!   voisin après, il se ferme à sa fin — le premier segment et le dernier
//!   disent quand la parole commence et finit ;
//! - un écart vide ou renversé — deux voisins bout à bout, un moteur qui
//!   rend ses mots dans le désordre — ne peut pas porter de mot : la suite
//!   se partage alors l'union des intervalles de ses voisins, et chevauche
//!   ceux-ci, ce que la confiance nulle signale.
//!
//! Le partage est exact : le mot `r` sur `k` d'un écart `[a, a + d)` est
//! `[a + d·r/k, a + d·(r+1)/k)`, en rationnels.

use svarog_timeline::{Ratio, TimeRange, Timecode};

use crate::confidence::Confidence;
use crate::error::Error;
use crate::segment::Word;

use super::path::Pairing;
use super::token::Token;

/// Début et fin de la transcription : du premier segment au dernier.
pub(super) type Span = (Timecode, Timecode);

/// Les mots de `expected` placés selon `pairings` sur les mots `heard`,
/// dans `span`.
pub(super) fn place(
    expected: &[Token],
    pairings: &[Pairing],
    heard: &[&Word],
    span: Span,
) -> Result<Vec<Word>, Error> {
    let anchors: Vec<Option<(TimeRange, Confidence)>> = pairings
        .iter()
        .map(|pairing| match *pairing {
            Pairing::Exact(j) => Some((heard[j].range, heard[j].confidence)),
            Pairing::Substituted(j) => Some((heard[j].range, unconfirmed())),
            Pairing::Missing => None,
        })
        .collect();
    let mut words = Vec::with_capacity(expected.len());
    let mut at = 0;
    while let Some(token) = expected.get(at) {
        if let Some((range, confidence)) = anchors[at] {
            words.push(word(token, range, confidence));
            at += 1;
            continue;
        }
        let end = (at..expected.len())
            .find(|&rank| anchors[rank].is_some())
            .unwrap_or(expected.len());
        let before = at.checked_sub(1).and_then(|rank| anchors[rank]);
        let after = anchors.get(end).copied().flatten();
        let neighbours = (
            before.map(|(range, _)| range),
            after.map(|(range, _)| range),
        );
        words.extend(share(&expected[at..end], neighbours, span)?);
        at = end;
    }
    Ok(words)
}

/// Les mots manquants `run` placés à parts égales entre leurs voisins.
fn share(
    run: &[Token],
    (before, after): (Option<TimeRange>, Option<TimeRange>),
    span: Span,
) -> Result<Vec<Word>, Error> {
    let unplaced = |detail: String| Error::WordUnplaced {
        text: run
            .first()
            .map_or_else(String::new, |token| token.text.clone()),
        detail,
    };
    let gap = gap(before, after, span).map_err(|error| unplaced(error.to_string()))?;
    let count = u32::try_from(run.len())
        .map_err(|_| unplaced(format!("{} mots dans un même écart", run.len())))?;
    (0..count)
        .zip(run)
        .map(|(rank, token)| {
            let range = part(gap, rank, count).map_err(|error| unplaced(error.to_string()))?;
            Ok(word(token, range, unconfirmed()))
        })
        .collect()
}

/// L'écart entre `before` et `after`, bornés par `span` quand l'un manque ;
/// l'union des deux quand l'écart est vide.
fn gap(
    before: Option<TimeRange>,
    after: Option<TimeRange>,
    (opening, closing): Span,
) -> Result<TimeRange, svarog_timeline::Error> {
    let start = before.map_or(opening, |range| range.end());
    let end = after.map_or(closing, |range| range.start());
    if start < end {
        return between(start, end);
    }
    let neighbours = [before, after].into_iter().flatten();
    let first = neighbours.clone().map(|range| range.start()).min();
    let last = neighbours.map(|range| range.end()).max();
    match (first, last) {
        (Some(first), Some(last)) => between(first, last),
        // Sans voisin, `start < end` a déjà rendu la transcription entière :
        // ses segments ne sont jamais vides.
        _ => between(opening, closing),
    }
}

/// Le mot `rank` sur `count` de `gap`.
fn part(gap: TimeRange, rank: u32, count: u32) -> Result<TimeRange, svarog_timeline::Error> {
    let at = |rank: u32| -> Result<Timecode, svarog_timeline::Error> {
        let offset = gap
            .duration()
            .checked_mul_ratio(Ratio::new(i64::from(rank), count)?)?;
        gap.start().checked_add(offset)
    };
    between(at(rank)?, at(rank + 1)?)
}

fn between(start: Timecode, end: Timecode) -> Result<TimeRange, svarog_timeline::Error> {
    TimeRange::new(start, end.checked_sub(start)?)
}

fn word(token: &Token, range: TimeRange, confidence: Confidence) -> Word {
    Word {
        range,
        text: token.text.clone(),
        confidence,
    }
}

/// Confiance nulle : ce que la transcription ne confirme pas.
fn unconfirmed() -> Confidence {
    match Ratio::new(0, 1).map(Confidence::new) {
        Ok(Ok(zero)) => zero,
        // `0/1` : base non nulle, numérateur ni négatif ni au-dessus d'elle.
        _ => unreachable!("0/1 est une probabilité"),
    }
}

#[cfg(test)]
mod tests;
