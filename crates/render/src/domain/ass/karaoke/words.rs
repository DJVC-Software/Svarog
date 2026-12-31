//! Les mots des répliques et le temps de chacun, en centièmes de seconde.
//!
//! Une réplique d'un seul mot lui donne son temps exact : c'est ce qu'un
//! SRT « mot à mot » porte. Une réplique de plusieurs mots se partage
//! entre eux en proportion de leurs caractères — un mot long se dit plus
//! longtemps —, en entiers, arrondis vers le bas : le dernier finit
//! toujours avec la réplique.
//!
//! Un mot **clôt** son groupe s'il finit une réplique de plusieurs mots
//! ou une phrase ; il **finit une phrase** s'il porte un point final, ce
//! qui seul autorise un mot à rester seul dans son groupe (SV-478). En
//! capitales, la ponctuation qui borde un mot tombe après ce jugement :
//! elle a servi à couper.

use super::super::super::error::Error;
use super::super::super::srt::Cue;
use super::super::clock;

/// Un mot et l'intervalle où il est dit, `[start, end)` en centièmes.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(super) struct Word {
    pub(super) text: String,
    pub(super) start: u64,
    pub(super) end: u64,
    pub(super) closes: bool,
    pub(super) stop: bool,
    /// Le rang de la réplique qui le dit.
    pub(super) cue: usize,
}

/// Ce qui finit une phrase.
const STOPS: [char; 4] = ['.', '!', '?', '…'];
/// La ponctuation qu'un mot en capitales perd à ses bords.
const MARKS: [char; 10] = ['.', ',', '!', '?', ';', ':', '…', '"', '«', '»'];

/// Les mots de `cues`, dans l'ordre.
///
/// # Errors
///
/// [`Error::TimeOverflow`] si une borne ne s'écrit pas en centièmes.
pub(super) fn words(cues: &[Cue], uppercase: bool) -> Result<Vec<Word>, Error> {
    let mut words = Vec::new();
    for (rank, cue) in cues.iter().enumerate() {
        let start = clock::centis(cue.range.start())?;
        let end = clock::centis(cue.range.end())?;
        let mut said = shared(&cue.text, start, end);
        for word in &mut said {
            word.cue = rank;
        }
        if let [_, .., last] = said.as_mut_slice() {
            last.closes = true;
        }
        words.extend(said);
    }
    if uppercase {
        words.retain_mut(capital);
    }
    Ok(words)
}

/// `word` mis en capitales, sans la ponctuation de ses bords ; faux s'il
/// n'était que ponctuation.
fn capital(word: &mut Word) -> bool {
    word.text = word.text.trim_matches(MARKS.as_slice()).to_uppercase();
    !word.text.is_empty()
}

/// Les mots de `text`, `[start, end)` partagé selon leurs caractères.
fn shared(text: &str, start: u64, end: u64) -> Vec<Word> {
    let pieces: Vec<&str> = text.split_whitespace().collect();
    let length = |piece: &str| u64::try_from(piece.chars().count()).unwrap_or(u64::MAX);
    let total: u64 = pieces.iter().map(|piece| length(piece)).sum();
    let span = end.saturating_sub(start);
    let mut said = 0;
    let mut words = Vec::with_capacity(pieces.len());
    for piece in pieces {
        let from = start + span * said / total.max(1);
        said += length(piece);
        let to = start + span * said / total.max(1);
        let stop = piece.ends_with(STOPS.as_slice());
        words.push(Word {
            text: piece.to_owned(),
            start: from,
            end: to,
            closes: stop,
            stop,
            cue: 0,
        });
    }
    words
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_cue_of_several_words_is_shared_by_their_characters() {
        let words = shared("Un deux", 100, 160);
        let bounds: Vec<(u64, u64)> = words.iter().map(|w| (w.start, w.end)).collect();
        // « Un » : 2 caractères sur 6 ; « deux » : 4.
        assert_eq!(bounds, [(100, 120), (120, 160)]);
    }

    #[test]
    fn a_cue_of_one_word_gives_it_the_whole_cue() {
        let words = shared("Bonjour", 37, 91);
        assert_eq!((words[0].start, words[0].end), (37, 91));
    }

    #[test]
    fn a_word_ending_a_sentence_or_a_cue_of_several_closes_its_group()
    -> Result<(), Box<dyn std::error::Error>> {
        let cues = crate::domain::srt::cues(
            "1\n00:00:00,000 --> 00:00:01,000\nOui. Non mais\n\n\
             2\n00:00:01,000 --> 00:00:02,000\nSeul\n",
        )?;
        let closes: Vec<bool> = words(&cues, false)?.iter().map(|w| w.closes).collect();
        assert_eq!(closes, [true, false, true, false]);
        Ok(())
    }

    #[test]
    fn capitals_drop_the_punctuation_around_a_word() -> Result<(), Box<dyn std::error::Error>> {
        let cues =
            crate::domain::srt::cues("1\n00:00:00,000 --> 00:00:01,000\n« Oui », d'accord !\n")?;
        let said: Vec<String> = words(&cues, true)?.into_iter().map(|w| w.text).collect();
        assert_eq!(said, ["OUI", "D'ACCORD"]);
        Ok(())
    }

    #[test]
    fn a_blank_cue_gives_no_word() {
        assert!(shared(" \n ", 0, 100).is_empty());
    }
}
