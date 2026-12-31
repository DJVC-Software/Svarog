//! Alignement mot à mot : un texte attendu posé sur l'audio qui le dit.
//!
//! Deux usages : retimer des sous-titres corrigés à la main, dont le texte
//! n'est plus celui que le moteur a reconnu, et vérifier qu'une synthèse
//! dit le texte qu'on lui a donné. Dans les deux cas le texte est connu ; ce
//! qui manque, c'est quand chacun de ses mots est dit.
//!
//! [`Aligner`] demande une transcription au mot à n'importe quel
//! [`Transcriber`], dans la langue du texte, puis apparie les mots attendus
//! aux mots reconnus par distance d'édition sur des clés normalisées
//! (`token.rs`, `path.rs`) et place chaque mot attendu d'après son
//! appariement (`place.rs`). Le texte rendu est celui du texte attendu, pas
//! celui du moteur ; un mot que la transcription ne confirme pas — mal
//! reconnu, ou pas reconnu du tout — a une confiance nulle et un intervalle
//! estimé.
//!
//! Le port ne dit pas au moteur quel texte attendre : voir `### Écarts` de
//! SV-104 dans le journal des tickets.

use std::path::Path;
use std::sync::Arc;

use crate::error::Error;
use crate::language::LanguageTag;
use crate::port::{ModelSize, TranscribeOptions, Transcriber};
use crate::segment::{Segment, Word};
use crate::serbian::SERBIAN;
use crate::transcript::Transcript;

mod path;
mod place;
mod token;

/// Aligne un texte attendu sur l'audio qui le dit, par un [`Transcriber`].
pub struct Aligner {
    transcriber: Arc<dyn Transcriber>,
    model: ModelSize,
}

impl Aligner {
    /// Un aligneur qui transcrit par `transcriber` avec le modèle `model`.
    #[must_use]
    pub fn new(transcriber: Arc<dyn Transcriber>, model: ModelSize) -> Self {
        Self { transcriber, model }
    }

    /// Les mots de `text`, dans l'ordre, chacun avec l'intervalle où
    /// `audio` le dit. `lang` est la langue du texte : le moteur la reçoit
    /// imposée, et en serbe les deux alphabets se valent. Un texte sans
    /// lettre ni chiffre n'a pas de mot, et ne coûte pas de transcription.
    ///
    /// # Errors
    ///
    /// Celles du [`Transcriber`] ; [`Error::EmptyTranscript`] quand la
    /// transcription n'a aucun segment ; [`Error::WordUnplaced`] quand
    /// l'intervalle d'un mot non confirmé ne se calcule pas.
    pub fn align(&self, audio: &Path, text: &str, lang: &LanguageTag) -> Result<Vec<Word>, Error> {
        let serbian = lang.language() == SERBIAN;
        let expected = token::expected(text, serbian);
        if expected.is_empty() {
            return Ok(Vec::new());
        }
        let opts = TranscribeOptions {
            language: Some(lang.clone()),
            model: self.model,
            word_timestamps: true,
        };
        let transcript = self.transcriber.transcribe(audio, opts)?;
        Self::align_transcript(&transcript, text, lang)
    }

    /// Les mots de `text` placés sur une transcription déjà faite (SV-451)
    /// : ce que [`Aligner::align`] fait après avoir transcrit. Pour qui
    /// tient déjà la transcription d'un média entier et aligne le texte
    /// d'un passage — un clip — sur la part qui le couvre, sans
    /// retranscrire.
    ///
    /// # Errors
    ///
    /// [`Error::EmptyTranscript`] quand `transcript` n'a aucun segment et
    /// que `text` a des mots ; [`Error::WordUnplaced`] quand l'intervalle
    /// d'un mot non confirmé ne se calcule pas.
    pub fn align_transcript(
        transcript: &Transcript,
        text: &str,
        lang: &LanguageTag,
    ) -> Result<Vec<Word>, Error> {
        let serbian = lang.language() == SERBIAN;
        let expected = token::expected(text, serbian);
        if expected.is_empty() {
            return Ok(Vec::new());
        }
        words(&expected, transcript, serbian)
    }
}

/// Les mots `expected` placés sur `transcript`.
fn words(
    expected: &[token::Token],
    transcript: &Transcript,
    serbian: bool,
) -> Result<Vec<Word>, Error> {
    let segments = &transcript.segments;
    let opening = segments.iter().map(|segment| segment.range().start()).min();
    let closing = segments.iter().map(|segment| segment.range().end()).max();
    let (Some(opening), Some(closing)) = (opening, closing) else {
        return Err(Error::EmptyTranscript);
    };
    // Un mot reconnu sans clé — ponctuation que le moteur rend à part — ne
    // se dit pas : il n'entre pas dans l'appariement.
    let (heard, heard_keys): (Vec<&Word>, Vec<String>) = segments
        .iter()
        .flat_map(Segment::words)
        .map(|word| (word, token::key(&word.text, serbian)))
        .filter(|(_, key)| !key.is_empty())
        .unzip();
    let expected_keys: Vec<&str> = expected.iter().map(|token| token.key.as_str()).collect();
    let heard_keys: Vec<&str> = heard_keys.iter().map(String::as_str).collect();
    let pairings = path::pair(&expected_keys, &heard_keys);
    place::place(expected, &pairings, &heard, (opening, closing))
}

#[cfg(test)]
mod tests;
