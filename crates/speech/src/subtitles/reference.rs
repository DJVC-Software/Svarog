//! La transcription de référence des tests de sous-titres : ce que la
//! découpe sait faire, construit en code, pour l'instantané de chaque format
//! et l'aller-retour SRT.
//!
//! Six segments. Un court, horodaté au mot, qui finit à un tiers de seconde
//! pour montrer l'arrondi ; un long, horodaté au mot, replié sur quatre
//! lignes — deux sous-titres dont le second commence avec son premier mot ;
//! un en cyrillique sans horodatage au mot, replié sur trois lignes et
//! partagé à parts égales ; un corrigé à la main, avec son retour à la
//! ligne ; un avec les caractères que VTT échappe ; un qui passe l'heure.

use std::error::Error as StdError;

use svarog_timeline::{Ratio, TimeRange, Timecode};

use crate::confidence::Confidence;
use crate::language::LanguageTag;
use crate::segment::{Segment, Word};
use crate::transcript::Transcript;

fn certain() -> Result<Confidence, Box<dyn StdError>> {
    Ok(Confidence::new(Ratio::new(1, 1)?)?)
}

/// `[start, end)` en millisecondes.
fn millis(start: i64, end: i64) -> Result<TimeRange, Box<dyn StdError>> {
    let start = Timecode::new(start, 1_000)?;
    Ok(TimeRange::new(
        start,
        Timecode::new(end, 1_000)?.checked_sub(start)?,
    )?)
}

/// Un segment sans horodatage au mot.
fn plain(range: TimeRange, text: &str) -> Result<Segment, Box<dyn StdError>> {
    Ok(Segment::new(range, text, vec![], certain()?)?)
}

/// Un segment dont chaque mot est horodaté : les mots de `text` durent
/// `durations` millisecondes chacun, à la file depuis le début du segment.
fn timed(range: TimeRange, text: &str, durations: &[i64]) -> Result<Segment, Box<dyn StdError>> {
    let words: Vec<&str> = text.split_whitespace().collect();
    assert_eq!(words.len(), durations.len(), "chaque mot a sa durée");
    let mut at = range.start();
    let mut timed = Vec::with_capacity(words.len());
    for (word, &duration) in words.iter().zip(durations) {
        let duration = Timecode::new(duration, 1_000)?;
        timed.push(Word {
            range: TimeRange::new(at, duration)?,
            text: (*word).to_owned(),
            confidence: certain()?,
        });
        at = at.checked_add(duration)?;
    }
    Ok(Segment::new(range, text, timed, certain()?)?)
}

/// La transcription de référence, en français.
pub(super) fn reference() -> Result<Transcript, Box<dyn StdError>> {
    // 7/3 s : 2333,33 ms, 233,33 cs.
    let greeting = TimeRange::new(Timecode::new(0, 1)?, Timecode::new(7, 3)?)?;
    let segments = vec![
        timed(
            greeting,
            "Bonjour à tous, et bienvenue.",
            &[500, 200, 500, 300, 833],
        )?,
        timed(
            millis(2_500, 11_000)?,
            "Svarog est un moteur de montage vidéo piloté par un agent, qui transcrit, \
             traduit et synthétise la voix dans la langue cible.",
            &[
                450, 200, 150, 400, 150, 500, 450, 500, 200, 150, 600, 250, 700, 550, 200, 800,
                150, 500, 250, 150, 450, 700,
            ],
        )?,
        plain(
            millis(11_500, 19_500)?,
            "Сварог је мотор за монтажу видеа којим управља агент: он преписује говор, \
             преводи га и синтетише глас.",
        )?,
        plain(millis(20_000, 21_500)?, "Prva linija,\ndruga linija.")?,
        plain(
            millis(21_500, 22_500)?,
            "Questions & réponses : <en direct>",
        )?,
        plain(millis(3_661_500, 3_663_250)?, "Une heure plus tard.")?,
    ];
    Ok(Transcript {
        language: LanguageTag::parse("fr")?,
        segments,
    })
}
