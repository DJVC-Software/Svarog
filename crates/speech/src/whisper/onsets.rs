//! Le début de chaque mot recalé sur l'attaque que l'audio fait entendre
//! (SV-451).
//!
//! whisper.cpp horodate ses tokens par une heuristique : un mot qui suit
//! un silence commence souvent là où le précédent a fini, dans le
//! silence, et un mot glisse parfois d'un ou deux dixièmes. Mesuré sur une
//! voix au texte connu, l'écart médian au vrai début dépasse 140 ms avec
//! le modèle `base` ; c'est trop pour un karaoké, où l'œil voit le mot
//! s'allumer avant qu'il soit dit. L'alignement par DTW de whisper.cpp,
//! essayé, faisait pire (près de 280 ms).
//!
//! L'audio sait ce que le moteur devine : là où le son sort d'un silence,
//! un mot commence. Les attaques sont lues au pas de whisper, la
//! centiseconde (`attacks`) : une trame sonore après au moins
//! [`QUIET_CS`] trames sous le seuil. Le seuil suit le niveau de la voix
//! — un vingtième (−26 dB) de la trame que 95 % des autres ne dépassent
//! pas —, pour qu'un souffle de micro ne passe pas pour une attaque.
//!
//! Puis chaque segment apparie ses mots à ses attaques, dans l'ordre, au
//! moindre coût (`pair`) : apparier coûte l'écart, laisser un mot ou une
//! attaque sans partenaire coûte [`SKIP_CS`]. Un mot ne bouge donc que
//! vers une attaque à moins de deux fois cette pénalité de son début
//! estimé, et jamais en croisant un voisin. Dans une parole liée, sans
//! silence entre les mots, il n'y a pas d'attaque : les débuts du moteur
//! restent tels quels.

use super::time::Span;
use super::words::RawWord;

/// Trames calmes qu'une attaque demande avant elle, en centisecondes.
const QUIET_CS: usize = 3;
/// Ce que coûte un mot sans attaque, ou une attaque sans mot.
const SKIP_CS: i64 = 25;
/// Le seuil d'une trame sonore, en part du niveau de la voix.
const LEVEL_DIVISOR: f32 = 20.0;

/// Les attaques de `samples`, en centisecondes depuis le début, pour
/// `per_cs` échantillons par centiseconde.
pub(super) fn attacks(samples: &[f32], per_cs: usize) -> Vec<i64> {
    let levels: Vec<f32> = samples.chunks(per_cs.max(1)).map(rms).collect();
    let mut sorted = levels.clone();
    sorted.sort_by(f32::total_cmp);
    let Some(&voice) = sorted.get(sorted.len() * 95 / 100) else {
        return Vec::new();
    };
    let threshold = voice / LEVEL_DIVISOR;
    if threshold <= 0.0 {
        return Vec::new();
    }
    let loud: Vec<bool> = levels.iter().map(|level| *level >= threshold).collect();
    (0..loud.len())
        .filter(|&at| loud[at] && quiet_before(&loud, at))
        .filter_map(|at| i64::try_from(at).ok())
        .collect()
}

/// Vrai si les [`QUIET_CS`] trames avant `at` sont calmes, ou si `at`
/// ouvre l'audio.
fn quiet_before(loud: &[bool], at: usize) -> bool {
    loud[at.saturating_sub(QUIET_CS)..at]
        .iter()
        .all(|was_loud| !was_loud)
}

/// La moyenne quadratique d'une trame.
fn rms(frame: &[f32]) -> f32 {
    let energy: f32 = frame.iter().map(|sample| sample * sample).sum();
    #[expect(
        clippy::cast_precision_loss,
        reason = "une trame compte au plus quelques centaines d'échantillons"
    )]
    let count = frame.len().max(1) as f32;
    (energy / count).sqrt()
}

/// Les mots d'un segment, leur début recalé sur l'attaque que `pair` leur
/// donne ; un mot qui finissait avant sa nouvelle attaque garde sa durée,
/// et le mot d'avant s'arrête là où le suivant commence.
pub(super) fn snap(words: &mut [RawWord], attacks: &[i64]) {
    let starts: Vec<i64> = words.iter().map(|word| word.span.start()).collect();
    for (word, attack) in words.iter_mut().zip(pair(&starts, attacks)) {
        let Some(start) = attack else { continue };
        let (old_start, old_end) = (word.span.start(), word.span.end());
        let end = if start < old_end {
            old_end
        } else {
            start + (old_end - old_start)
        };
        word.span = Span::new(start, end);
    }
    for at in 1..words.len() {
        let next = words[at].span.start();
        let previous = words[at - 1].span;
        if previous.start() < next && next < previous.end() {
            words[at - 1].span = Span::new(previous.start(), next);
        }
    }
}

/// L'attaque de chaque début de `starts`, ou `None` : l'appariement
/// monotone de moindre coût, par programmation dynamique.
fn pair(starts: &[i64], attacks: &[i64]) -> Vec<Option<i64>> {
    let (rows, columns) = (starts.len() + 1, attacks.len() + 1);
    let mut cost = vec![0_i64; rows * columns];
    for row in 0..rows {
        for column in 0..columns {
            cost[row * columns + column] = cell(&cost, columns, (row, column), (starts, attacks));
        }
    }
    let mut paired = vec![None; starts.len()];
    let (mut row, mut column) = (starts.len(), attacks.len());
    while row > 0 && column > 0 {
        let here = cost[row * columns + column];
        let gap = (starts[row - 1] - attacks[column - 1]).abs();
        if here == cost[(row - 1) * columns + column - 1] + gap {
            paired[row - 1] = Some(attacks[column - 1]);
            (row, column) = (row - 1, column - 1);
        } else if here == cost[(row - 1) * columns + column] + SKIP_CS {
            row -= 1;
        } else {
            column -= 1;
        }
    }
    paired
}

/// Le coût de la case `(row, column)`, ses trois voisines déjà remplies.
fn cell(
    cost: &[i64],
    columns: usize,
    (row, column): (usize, usize),
    (starts, attacks): (&[i64], &[i64]),
) -> i64 {
    let at = |r: usize, c: usize| cost[r * columns + c];
    let mut best = i64::MAX;
    if row > 0 {
        best = best.min(at(row - 1, column) + SKIP_CS);
    }
    if column > 0 {
        best = best.min(at(row, column - 1) + SKIP_CS);
    }
    if row > 0 && column > 0 {
        let gap = (starts[row - 1] - attacks[column - 1]).abs();
        best = best.min(at(row - 1, column - 1) + gap);
    }
    if row == 0 && column == 0 { 0 } else { best }
}

#[cfg(test)]
mod tests;
