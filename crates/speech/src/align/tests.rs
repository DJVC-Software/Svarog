//! L'aligneur de bout en bout sur le double `Fixed` du port : une
//! transcription écrite à la main, en centièmes de seconde comme un moteur
//! les rend, et le résultat attendu écrit à la main lui aussi.

use std::error::Error as StdError;
use std::path::Path;
use std::sync::Arc;

use svarog_timeline::{Ratio, TimeRange, Timecode};

use crate::confidence::Confidence;
use crate::error::Error;
use crate::language::LanguageTag;
use crate::port::ModelSize;
use crate::port::tests::Fixed;
use crate::segment::{Segment, Word};
use crate::transcript::Transcript;

use super::Aligner;

type TestResult = Result<(), Box<dyn StdError>>;

/// Un mot rendu : son texte, son intervalle, sa confiance.
type Placed = (String, TimeRange, Ratio);

/// `[start, end)` en centièmes de seconde.
fn cs(start: i64, end: i64) -> Result<TimeRange, Box<dyn StdError>> {
    Ok(TimeRange::new(
        Timecode::new(start, 100)?,
        Timecode::new(end - start, 100)?,
    )?)
}

fn heard(text: &str, start: i64, end: i64) -> Result<Word, Box<dyn StdError>> {
    Ok(Word {
        range: cs(start, end)?,
        text: text.to_owned(),
        confidence: Confidence::new(Ratio::new(9, 10)?)?,
    })
}

fn segment(start: i64, end: i64, words: Vec<Word>) -> Result<Segment, Box<dyn StdError>> {
    let text: String = words.iter().map(|word| word.text.as_str()).collect();
    Ok(Segment::new(
        cs(start, end)?,
        text,
        words,
        Confidence::new(Ratio::new(9, 10)?)?,
    )?)
}

fn aligned(
    transcript: Transcript,
    text: &str,
    lang: &LanguageTag,
) -> Result<Vec<Placed>, Box<dyn StdError>> {
    let aligner = Aligner::new(Arc::new(Fixed(transcript)), ModelSize::Small);
    Ok(aligner
        .align(Path::new("voix.wav"), text, lang)?
        .into_iter()
        .map(|word| (word.text, word.range, word.confidence.get()))
        .collect())
}

/// Ce qu'un moteur rend de la phrase de dix mots : blancs en tête,
/// apostrophe droite, « Svarog » mal reconnu, « canapé » perdu, la
/// ponctuation collée au dernier mot.
fn ten_words_heard(fr: &LanguageTag) -> Result<Transcript, Box<dyn StdError>> {
    Ok(Transcript {
        language: fr.clone(),
        segments: vec![
            segment(
                0,
                200,
                vec![
                    heard(" le", 0, 30)?,
                    heard(" petit", 30, 70)?,
                    heard(" chat", 70, 110)?,
                    heard(" de", 110, 130)?,
                    heard(" Svarogue", 130, 200)?,
                ],
            )?,
            segment(
                200,
                400,
                vec![
                    heard(" dort", 200, 240)?,
                    heard(" sur", 240, 260)?,
                    heard(" l'ancien", 260, 320)?,
                    heard(" rouge.", 350, 400)?,
                ],
            )?,
        ],
    })
}

#[test]
fn a_ten_word_sentence_is_placed_on_the_words_the_engine_heard() -> TestResult {
    let fr = LanguageTag::parse("fr")?;
    let words = aligned(
        ten_words_heard(&fr)?,
        "Le petit chat de Svarog dort sur l’ancien canapé rouge.",
        &fr,
    )?;
    let (sure, zero) = (Ratio::new(9, 10)?, Ratio::new(0, 1)?);
    let expected = [
        ("Le", cs(0, 30)?, sure),
        ("petit", cs(30, 70)?, sure),
        ("chat", cs(70, 110)?, sure),
        ("de", cs(110, 130)?, sure),
        ("Svarog", cs(130, 200)?, zero),
        ("dort", cs(200, 240)?, sure),
        ("sur", cs(240, 260)?, sure),
        ("l’ancien", cs(260, 320)?, sure),
        ("canapé", cs(320, 350)?, zero),
        ("rouge.", cs(350, 400)?, sure),
    ];
    let expected: Vec<Placed> = expected
        .into_iter()
        .map(|(text, range, confidence)| (text.to_owned(), range, confidence))
        .collect();
    assert_eq!(words, expected);
    Ok(())
}

#[test]
fn serbian_latin_text_aligns_on_a_cyrillic_transcription() -> TestResult {
    let transcript = Transcript {
        language: LanguageTag::parse("sr-Cyrl")?,
        segments: vec![segment(
            0,
            100,
            vec![heard("Његош", 0, 50)?, heard("пише.", 50, 100)?],
        )?],
    };
    let words = aligned(transcript, "Njegoš piše.", &LanguageTag::parse("sr-Latn")?)?;
    let sure = Ratio::new(9, 10)?;
    assert_eq!(
        words,
        [
            ("Njegoš".to_owned(), cs(0, 50)?, sure),
            ("piše.".to_owned(), cs(50, 100)?, sure),
        ]
    );
    Ok(())
}

#[test]
fn a_transcription_without_word_timestamps_shares_its_segments() -> TestResult {
    let fr = LanguageTag::parse("fr")?;
    let transcript = Transcript {
        language: fr.clone(),
        segments: vec![segment(100, 200, vec![])?, segment(200, 300, vec![])?],
    };
    let words = aligned(transcript, "le chat", &fr)?;
    let zero = Ratio::new(0, 1)?;
    assert_eq!(
        words,
        [
            ("le".to_owned(), cs(100, 200)?, zero),
            ("chat".to_owned(), cs(200, 300)?, zero),
        ]
    );
    Ok(())
}

#[test]
fn a_text_without_words_aligns_to_nothing_even_on_an_empty_transcription() -> TestResult {
    let fr = LanguageTag::parse("fr")?;
    let empty = Transcript {
        language: fr.clone(),
        segments: vec![],
    };
    assert!(aligned(empty, " — ! ", &fr)?.is_empty());
    Ok(())
}

#[test]
fn a_transcription_without_segments_is_refused() -> TestResult {
    let fr = LanguageTag::parse("fr")?;
    let empty = Transcript {
        language: fr.clone(),
        segments: vec![],
    };
    let aligner = Aligner::new(Arc::new(Fixed(empty)), ModelSize::Small);
    let refused = aligner.align(Path::new("voix.wav"), "le chat", &fr);
    assert_eq!(refused, Err(Error::EmptyTranscript));
    assert_eq!(
        refused.map_err(|error| error.to_string()),
        Err("transcription sans segment : aucun instant où placer le texte".to_owned())
    );
    Ok(())
}

#[test]
fn a_transcription_already_made_places_the_text_as_the_aligner_would() -> TestResult {
    let fr = LanguageTag::parse("fr")?;
    let text = "Le petit chat de Svarog dort sur l’ancien canapé rouge.";
    let placed: Vec<Placed> = Aligner::align_transcript(&ten_words_heard(&fr)?, text, &fr)?
        .into_iter()
        .map(|word| (word.text, word.range, word.confidence.get()))
        .collect();
    assert_eq!(placed, aligned(ten_words_heard(&fr)?, text, &fr)?);
    assert_eq!(placed.len(), 10);
    Ok(())
}
