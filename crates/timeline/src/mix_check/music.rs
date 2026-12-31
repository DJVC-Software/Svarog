//! La musique sous la voix : pendant chaque réplique, elle doit baisser
//! d'au moins [`MixThresholds::music_drop`](super::MixThresholds::music_drop)
//! décibels.
//!
//! **La baisse est celle que le rendu applique** : le ducking de la piste
//! de musique (SV-414), quand il la fait baisser sous la piste de la
//! réplique ; rien sinon. C'est la même enveloppe que le compilateur
//! pose (`render/src/compile/duck.rs`), lue ici sans écouter.
//!
//! **Une alerte par clip de musique**, du début de la première réplique
//! mal couverte à la fin de la dernière : une musique non baissée sous
//! quatre répliques est un seul défaut, pas quatre.

use crate::error::Error;
use crate::ids::ClipId;
use crate::range::TimeRange;
use crate::timeline::Timeline;
use crate::track::Track;

use super::{Alert, Defect, Placed, Role, between};

/// Chaque clip de musique entendu qui ne baisse pas assez sous une voix.
pub(super) fn undercut(
    timeline: &Timeline,
    voices: &[Placed],
    least: i32,
) -> Result<Vec<Alert>, Error> {
    let mut alerts = Vec::new();
    let tracks = timeline.tracks().iter();
    let music = tracks
        .filter(|track| timeline.exported(track) && Role::of(timeline, track) == Some(Role::Music));
    for track in music {
        for clip in track.clips().values().filter(|clip| clip.enabled) {
            let span = clip.timeline_range()?;
            let short: Vec<&Placed> = voices
                .iter()
                .filter(|voice| voice.span.overlaps(&span) && drop(track, voice) < least)
                .collect();
            if let Some(alert) = alert((track, clip.id, span), &short)? {
                alerts.push(alert);
            }
        }
    }
    Ok(alerts)
}

/// L'alerte du clip de musique `clip`, de `span` sur `track`, sous les
/// répliques `short` qu'il ne laisse pas assez passer ; `None` sans elles.
fn alert(
    (track, clip, span): (&Track, ClipId, TimeRange),
    short: &[&Placed],
) -> Result<Option<Alert>, Error> {
    let Some(first) = short.first() else {
        return Ok(None);
    };
    let ends = short.iter().map(|voice| voice.span.end());
    let end = ends.max().unwrap_or(span.end()).min(span.end());
    let range = between(first.span.start().max(span.start()), end)?;
    let lowest = short.iter().map(|voice| drop(track, voice)).min();
    Ok(range.map(|range| Alert {
        defect: Defect::MusicNotDucked {
            drop: lowest.unwrap_or(0),
        },
        range,
        tracks: vec![track.id(), first.track],
        clips: vec![clip],
    }))
}

/// De combien `music` baisse sous la réplique `voice`, en décibels.
fn drop(music: &Track, voice: &Placed) -> i32 {
    music
        .duck
        .filter(|duck| duck.under == voice.track)
        .map_or(0, |duck| duck.depth.value())
}
