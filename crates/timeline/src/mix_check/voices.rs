//! Les voix entre elles : deux répliques qui se chevauchent, et un blanc
//! trop long entre deux répliques.
//!
//! **Le dialogue est la suite des répliques, toutes pistes de voix
//! confondues** : un blanc se mesure entre la fin la plus tardive de ce
//! qui précède et le début de la réplique suivante, et seulement entre
//! deux répliques — avant la première et après la dernière, il n'y a pas
//! de dialogue.

use crate::error::Error;
use crate::timecode::Timecode;

use super::{Alert, Defect, Placed, between};

/// Chaque chevauchement de deux clips de voix de pistes différentes.
pub(super) fn overlaps(voices: &[Placed]) -> Result<Vec<Alert>, Error> {
    let mut alerts = Vec::new();
    for (rank, first) in voices.iter().enumerate() {
        let later = voices.iter().skip(rank + 1);
        let starting = later.take_while(|second| second.span.start() < first.span.end());
        for second in starting.filter(|second| second.track != first.track) {
            if let Some(range) = first.span.intersection(&second.span)? {
                alerts.push(Alert {
                    defect: Defect::VoiceOverlap,
                    range,
                    tracks: vec![first.track, second.track],
                    clips: vec![first.clip, second.clip],
                });
            }
        }
    }
    Ok(alerts)
}

/// Chaque blanc de plus de `gap` entre deux répliques.
pub(super) fn gaps(voices: &[Placed], gap: Timecode) -> Result<Vec<Alert>, Error> {
    let mut alerts = Vec::new();
    let Some(first) = voices.first() else {
        return Ok(alerts);
    };
    let mut last = first;
    for next in &voices[1..] {
        if let Some(range) = between(last.span.end(), next.span.start())?
            && range.duration() > gap
        {
            alerts.push(Alert {
                defect: Defect::DialogueGap,
                range,
                tracks: dedup(vec![last.track, next.track]),
                clips: vec![last.clip, next.clip],
            });
        }
        if next.span.end() > last.span.end() {
            last = next;
        }
    }
    Ok(alerts)
}

/// `tracks` sans doublon, dans l'ordre.
fn dedup<T: PartialEq>(mut items: Vec<T>) -> Vec<T> {
    items.dedup();
    items
}
