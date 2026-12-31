//! Des transcriptions de médias aux mots de la piste.
//!
//! Chaque média est transcrit une fois ; chaque part n'en garde que les
//! mots qui commencent dans sa source — un mot coupé par la fin du clip y
//! est rogné, comme le son —, portés au temps de la piste :
//! `position + (t − début de la source) / vitesse`, en rationnels exacts.

use std::collections::BTreeMap;

use svarog_speech::{Segment, TranscribeOptions, Transcriber, Transcript, Word};
use svarog_timeline::{MediaId, TimeRange, Timecode};

use crate::error::ToolError;

use super::{Piece, Plan, Texts, WordsRequest, aligned};

/// Les mots de `plan`, transcrits par `transcriber` selon `request`.
pub(super) fn words(
    transcriber: &dyn Transcriber,
    plan: &Plan,
    request: &WordsRequest,
) -> Result<Vec<Word>, ToolError> {
    let heard = transcribed(transcriber, plan, request)?;
    let parts = plan
        .pieces
        .iter()
        .map(|piece| {
            let Some(transcript) = heard.get(&piece.media) else {
                unreachable!("le plan extrait l'audio du média de chacune de ses parts")
            };
            excerpt(transcript, piece)
        })
        .collect::<Result<Vec<_>, ToolError>>()?;
    let language = request.language.as_ref();
    match &request.texts {
        Texts::Heard => Ok(parts
            .iter()
            .flat_map(|part| part.segments.iter().flat_map(Segment::words).cloned())
            .collect()),
        Texts::Whole(text) => {
            let Some(first) = parts.first() else {
                return Ok(Vec::new());
            };
            let whole = Transcript {
                language: first.language.clone(),
                segments: parts
                    .iter()
                    .flat_map(|part| part.segments.clone())
                    .collect(),
            };
            aligned(&whole, text, language)
        }
        Texts::PerClip(texts) => parts
            .iter()
            .zip(texts)
            .map(|(part, text)| aligned(part, text, language))
            .collect::<Result<Vec<_>, _>>()
            .map(|words| words.into_iter().flatten().collect()),
    }
}

/// La transcription de chaque média du plan, une fois chacun.
fn transcribed(
    transcriber: &dyn Transcriber,
    plan: &Plan,
    request: &WordsRequest,
) -> Result<BTreeMap<MediaId, Transcript>, ToolError> {
    plan.audio
        .iter()
        .map(|(media, audio)| {
            let opts = TranscribeOptions {
                language: request.language.clone(),
                model: request.model,
                word_timestamps: true,
            };
            Ok((*media, transcriber.transcribe(audio, opts)?))
        })
        .collect()
}

/// La part de `transcript` que `piece` joue, au temps de la piste : ses
/// segments rognés à la source, sans ceux qui n'y gardent aucun mot.
pub(super) fn excerpt(transcript: &Transcript, piece: &Piece) -> Result<Transcript, ToolError> {
    let mut segments = Vec::new();
    for segment in &transcript.segments {
        let words: Vec<Word> = segment
            .words()
            .iter()
            .filter(|word| piece.source.contains(word.range.start()))
            .map(|word| {
                Ok(Word {
                    range: onto(clipped(word.range, piece.source)?, piece)?,
                    text: word.text.clone(),
                    confidence: word.confidence,
                })
            })
            .collect::<Result<_, ToolError>>()?;
        let Some(range) = hull(&words)? else {
            continue;
        };
        segments.push(Segment::new(
            range,
            segment.text(),
            words,
            segment.confidence(),
        )?);
    }
    Ok(Transcript {
        language: transcript.language.clone(),
        segments,
    })
}

/// `range` rogné à la fin de `source` ; son début y est déjà.
fn clipped(range: TimeRange, source: TimeRange) -> Result<TimeRange, ToolError> {
    let end = range.end().min(source.end());
    Ok(TimeRange::new(
        range.start(),
        end.checked_sub(range.start())?,
    )?)
}

/// `range`, du temps du média au temps de la piste.
fn onto(range: TimeRange, piece: &Piece) -> Result<TimeRange, ToolError> {
    let at = |instant: Timecode| -> Result<Timecode, ToolError> {
        Ok(instant
            .checked_sub(piece.source.start())?
            .checked_div(piece.speed)?
            .checked_add(piece.position)?)
    };
    let start = at(range.start())?;
    Ok(TimeRange::new(start, at(range.end())?.checked_sub(start)?)?)
}

/// Du premier début à la dernière fin de `words` ; `None` sans mot.
fn hull(words: &[Word]) -> Result<Option<TimeRange>, ToolError> {
    let start = words.iter().map(|word| word.range.start()).min();
    let end = words.iter().map(|word| word.range.end()).max();
    let (Some(start), Some(end)) = (start, end) else {
        return Ok(None);
    };
    Ok(Some(TimeRange::new(start, end.checked_sub(start)?)?))
}
