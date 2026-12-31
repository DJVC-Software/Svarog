//! Les groupes de mots du karaoké, équilibrés (SV-478).
//!
//! **D'abord les phrases** : les mots se coupent en suites à chaque mot qui
//! clôt (fin de phrase, fin d'une réplique de plusieurs mots) et à chaque
//! silence d'au moins une demi-seconde. **Puis l'équilibre** : une suite de
//! `n` mots en groupes de `size` au plus en fait `⌈n / size⌉` groupes de
//! tailles voisines — quatre mots par trois donnent deux et deux, jamais
//! trois et un ; cinq mots par deux en donnent trois et deux, plutôt que
//! de laisser le dernier seul. **Un mot seul est rattaché à son voisin**, sauf s'il fait
//! une phrase à lui seul : la ponctuation ou un silence ne laissent plus
//! un mot isolé à l'image.

use std::ops::Range;

use super::words::Word;

/// Un silence qui coupe une suite, en centièmes de seconde.
const PAUSE: u64 = 50;

/// Les groupes de `words`, `size` mots au plus.
pub(super) fn groups(words: &[Word], size: usize) -> Vec<&[Word]> {
    let size = size.max(1);
    let mut groups = Vec::new();
    for run in joined(words, runs(words)) {
        let count = run.len();
        let mut parts = count.div_ceil(size);
        // Un groupe d'un mot seul se rattache à son voisin, quitte à
        // dépasser d'un mot la taille demandée.
        if size > 1 && parts > 1 && count < 2 * parts {
            parts -= 1;
        }
        let mut first = run.start;
        for rank in 0..parts {
            let length = count / parts + usize::from(rank < count % parts);
            groups.push(&words[first..first + length]);
            first += length;
        }
    }
    groups
}

/// Les suites de mots, coupées après un mot qui clôt et à un silence.
fn runs(words: &[Word]) -> Vec<Range<usize>> {
    let mut runs = Vec::new();
    let mut first = 0;
    for at in 1..=words.len() {
        let before = &words[at - 1];
        let pause = words
            .get(at)
            .is_some_and(|word| word.start.saturating_sub(before.end) >= PAUSE);
        if at == words.len() || pause || before.closes {
            runs.push(first..at);
            first = at;
        }
    }
    runs
}

/// Les suites, chaque mot seul rattaché à la précédente si elle ne finit
/// pas une phrase, sinon à la suivante s'il n'en finit pas une lui-même.
fn joined(words: &[Word], runs: Vec<Range<usize>>) -> Vec<Range<usize>> {
    let mut kept: Vec<Range<usize>> = Vec::new();
    let mut waiting: Option<usize> = None;
    for mut run in runs {
        if let Some(start) = waiting.take() {
            run.start = start;
        }
        let single = run.len() == 1;
        let after_stop = kept.last().is_none_or(|before| words[before.end - 1].stop);
        if single && !(words[run.start].stop && after_stop) {
            if let Some(before) = kept.last_mut().filter(|_| !after_stop) {
                before.end = run.end;
                continue;
            }
            if !words[run.start].stop {
                waiting = Some(run.start);
                continue;
            }
        }
        kept.push(run);
    }
    if let Some(start) = waiting {
        match kept.last_mut() {
            Some(before) => before.end = words.len(),
            None => kept.push(start..words.len()),
        }
    }
    kept
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Des mots d'un dixième de seconde, collés ; `.` finit une phrase et
    /// `|` marque un silence avant le mot.
    fn said(text: &str) -> Vec<Word> {
        let mut at = 0;
        text.split_whitespace()
            .map(|piece| {
                if piece.starts_with('|') {
                    at += PAUSE;
                }
                let piece = piece.trim_start_matches('|');
                let stop = piece.ends_with('.');
                let word = Word {
                    text: piece.to_owned(),
                    start: at,
                    end: at + 10,
                    closes: stop,
                    stop,
                    cue: 0,
                };
                at += 10;
                word
            })
            .collect()
    }

    fn texts(words: &[Word], size: usize) -> Vec<String> {
        groups(words, size)
            .iter()
            .map(|group| {
                let texts: Vec<&str> = group.iter().map(|word| word.text.as_str()).collect();
                texts.join(" ")
            })
            .collect()
    }

    #[test]
    fn four_words_by_three_make_two_and_two() {
        let words = said("The floor is lava.");
        assert_eq!(texts(&words, 3), ["The floor", "is lava."]);
    }

    #[test]
    fn five_words_by_two_make_three_and_two_rather_than_a_lone_word() {
        let words = said("Une deux trois quatre cinq.");
        assert_eq!(texts(&words, 2), ["Une deux trois", "quatre cinq."]);
    }

    #[test]
    fn a_sentence_of_one_word_stays_alone() {
        let words = said("Yes. It worked.");
        assert_eq!(texts(&words, 3), ["Yes.", "It worked."]);
    }

    #[test]
    fn a_word_left_alone_by_a_silence_joins_the_group_before() {
        let words = said("Lava hates |confidence");
        assert_eq!(texts(&words, 3), ["Lava hates confidence"]);
    }

    #[test]
    fn a_word_alone_after_a_sentence_joins_the_next_group() {
        let words = said("Go. Step |two the floor");
        assert_eq!(texts(&words, 3), ["Go.", "Step two", "the floor"]);
    }
}
