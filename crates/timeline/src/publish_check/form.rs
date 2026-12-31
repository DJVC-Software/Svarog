//! La forme de la vidéo : sa durée, sa fin, et la place de ses titres
//! sous l'interface du réseau.

use crate::clip::Clip;
use crate::error::Error;
use crate::timecode::Timecode;
use crate::timeline::Timeline;
use crate::track::TrackKind;

use super::{Network, Tip, Topic, Verdict, seconds, tip};

/// La durée dans la plage usuelle du format.
pub(super) fn duration(timeline: &Timeline, network: Network) -> Tip {
    let (least, most) = network.usual_seconds();
    let length = timeline.duration();
    let bound = |seconds| Timecode::new(seconds, 1).unwrap_or(Timecode::ZERO);
    let (low, high) = (bound(least), bound(most));
    let (verdict, at, said) = if length < low {
        (Verdict::Review, Timecode::ZERO, "sous la")
    } else if length > high {
        (Verdict::Review, high, "au-delà de la")
    } else {
        (Verdict::Good, Timecode::ZERO, "dans la")
    };
    let note = format!(
        "{}, {said} plage usuelle de {} ({least} à {most} s, sans valeur officielle)",
        seconds(length),
        network.name()
    );
    tip(Topic::Duration, verdict, note, at)
}

/// Facultatif : la fin reprend le plan du début, et la vidéo s'enchaîne
/// sur elle-même.
///
/// # Errors
///
/// [`Error::Overflow`] si une borne de clip sort de l'étendue des
/// instants.
pub(super) fn looping(timeline: &Timeline) -> Result<Tip, Error> {
    let mut shots: Vec<(&Clip, Timecode)> = Vec::new();
    let pictures = timeline.tracks().iter();
    for track in pictures.filter(|track| track.kind() == TrackKind::Video) {
        for clip in track.clips().values().filter(|clip| clip.enabled) {
            shots.push((clip, clip.timeline_range()?.end()));
        }
    }
    let first = shots.iter().min_by_key(|(clip, _)| clip.position);
    let last = shots.iter().max_by_key(|(_, end)| *end);
    let (Some((first, _)), Some((last, _))) = (first, last) else {
        return Ok(tip(
            Topic::Loop,
            Verdict::Unknown,
            "Facultatif : aucun plan vidéo".to_owned(),
            Timecode::ZERO,
        ));
    };
    let looped = first.id != last.id && first.media == last.media;
    let (verdict, note) = if looped {
        (Verdict::Good, "La fin reprend le plan du début")
    } else {
        (
            Verdict::Review,
            "Facultatif : une fin qui enchaîne sur le début fait revoir la vidéo",
        )
    };
    let mut found = tip(Topic::Loop, verdict, note.to_owned(), last.position);
    found.clips.push(last.id);
    Ok(found)
}
