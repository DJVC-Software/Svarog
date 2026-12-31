//! Qui répond à quoi : chaque mot attendu apparié, ou non, à un mot
//! reconnu, par distance d'édition sur les clés.
//!
//! Levenshtein sur des mots, non sur des lettres : garder un mot coûte 0,
//! en substituer un, omettre un mot attendu ou passer un mot reconnu
//! coûtent 1. La matrice pleine se remplit, puis le chemin se relit depuis
//! le coin : à coût égal, la diagonale d'abord — un mot mal reconnu reste
//! face à sa place plutôt que d'être compté deux fois —, puis le mot reconnu
//! passé, enfin le mot attendu omis.
//!
//! Coût : `(n + 1) × (m + 1)` cellules `u32`, en temps comme en mémoire.
//! Dix minutes de parole, environ 1 500 mots de chaque côté, font 2,25 M
//! cellules, 9 Mo ; une heure, 81 M cellules et 324 Mo. Aucune bande ni
//! découpe par segment n'est posée : pas avant une mesure qui la réclame.

/// Ce qu'un mot attendu est devenu dans la transcription.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum Pairing {
    /// Face au mot reconnu de ce rang, même clé.
    Exact(usize),
    /// Face au mot reconnu de ce rang, clé différente.
    Substituted(usize),
    /// Aucun mot reconnu en face.
    Missing,
}

/// Distances d'édition entre chaque préfixe des deux suites, rang par rang.
struct Table {
    cells: Vec<u32>,
    width: usize,
}

impl Table {
    fn at(&self, expected: usize, recognized: usize) -> u32 {
        self.cells[expected * self.width + recognized]
    }
}

/// L'appariement de chaque mot de `expected`, dans l'ordre, aux mots de
/// `recognized`.
pub(super) fn pair<K: PartialEq>(expected: &[K], recognized: &[K]) -> Vec<Pairing> {
    let table = distances(expected, recognized);
    let mut pairings = vec![Pairing::Missing; expected.len()];
    let (mut i, mut j) = (expected.len(), recognized.len());
    while i > 0 {
        if j > 0 {
            let same = expected[i - 1] == recognized[j - 1];
            if table.at(i, j) == table.at(i - 1, j - 1) + u32::from(!same) {
                pairings[i - 1] = if same {
                    Pairing::Exact(j - 1)
                } else {
                    Pairing::Substituted(j - 1)
                };
                (i, j) = (i - 1, j - 1);
                continue;
            }
            if table.at(i, j) == table.at(i, j - 1) + 1 {
                j -= 1;
                continue;
            }
        }
        i -= 1;
    }
    pairings
}

fn distances<K: PartialEq>(expected: &[K], recognized: &[K]) -> Table {
    let width = recognized.len() + 1;
    let mut cells = vec![0_u32; (expected.len() + 1) * width];
    for j in 1..width {
        cells[j] = cells[j - 1] + 1;
    }
    for (i, wanted) in expected.iter().enumerate() {
        let (above, row) = cells[i * width..(i + 2) * width].split_at_mut(width);
        row[0] = above[0] + 1;
        for (j, heard) in recognized.iter().enumerate() {
            let keep = above[j] + u32::from(wanted != heard);
            row[j + 1] = keep.min(above[j + 1] + 1).min(row[j] + 1);
        }
    }
    Table { cells, width }
}

#[cfg(test)]
mod tests {
    use super::Pairing::{Exact, Missing, Substituted};
    use super::*;

    fn words(text: &str) -> Vec<&str> {
        text.split(' ').filter(|word| !word.is_empty()).collect()
    }

    fn paired(expected: &str, recognized: &str) -> Vec<Pairing> {
        pair(&words(expected), &words(recognized))
    }

    #[test]
    fn identical_sequences_pair_every_word_to_its_rank() {
        assert_eq!(
            paired("le chat dort", "le chat dort"),
            [Exact(0), Exact(1), Exact(2)]
        );
    }

    #[test]
    fn a_misrecognized_word_stays_in_front_of_its_place() {
        assert_eq!(
            paired("le chat dort", "le chas dort"),
            [Exact(0), Substituted(1), Exact(2)]
        );
    }

    #[test]
    fn a_word_the_engine_dropped_is_missing_and_the_rest_still_pairs() {
        assert_eq!(
            paired("le petit chat dort", "le chat dort"),
            [Exact(0), Missing, Exact(1), Exact(2)]
        );
    }

    #[test]
    fn a_word_the_engine_added_is_passed_over() {
        assert_eq!(
            paired("le chat dort", "euh le chat dort bien"),
            [Exact(1), Exact(2), Exact(3)]
        );
    }

    #[test]
    fn nothing_recognized_leaves_every_word_missing() {
        assert_eq!(paired("le chat", ""), [Missing, Missing]);
        assert!(paired("", "le chat").is_empty());
    }

    #[test]
    fn ten_minutes_of_speech_pair_in_one_pass() {
        // 1 500 mots de chaque côté, un sur cent mal reconnu : 2,25 M
        // cellules. La durée du test, dans le rapport de nextest, est le
        // coût mesuré.
        let expected: Vec<String> = (0..1_500).map(|rank| format!("w{rank}")).collect();
        let mut recognized = expected.clone();
        for rank in (50..1_500).step_by(100) {
            recognized[rank] = format!("x{rank}");
        }
        let pairings = pair(&expected, &recognized);
        let substituted = pairings
            .iter()
            .enumerate()
            .filter(|&(rank, pairing)| *pairing == Substituted(rank))
            .count();
        let exact = pairings
            .iter()
            .enumerate()
            .filter(|&(rank, pairing)| *pairing == Exact(rank))
            .count();
        assert_eq!((exact, substituted), (1_485, 15));
    }
}
