//! Le suivi d'un sujet posé sur la timeline (SV-486) : chaque image du
//! fichier devient une zone à éviter le temps où elle s'affiche.
//!
//! **Les images comptent depuis le début du média** : avec `media_id`,
//! chaque clip qui montre ce média reprend les images de sa source — son
//! rognage de début, sa vitesse, son sens —, si bien que les plans d'un
//! même rendu découpé par `cuts` partagent un seul fichier. Sans
//! `media_id`, l'image 0 est le début de la timeline : un suivi du
//! montage entier.
//!
//! **Des images voisines au même cadre n'en font qu'une zone** : un sujet
//! immobile ne pèse pas une zone par image.

use svarog_timeline::{Area, Avoid, Clip, ClipId, MediaId, TimeRange, Timecode, Timeline};

use super::track::Track;

/// Les zones de `track` sur `timeline`, rapportées aux clips de `media`
/// s'il est donné.
pub(super) fn zones(track: &Track, timeline: &Timeline, media: Option<MediaId>) -> Vec<Avoid> {
    let mut zones = Vec::new();
    let Some(media) = media else {
        for (frame, areas) in &track.frames {
            if let Some(during) = shown(track.fps, *frame) {
                zones.extend(areas.iter().map(|area| zone(*area, None, during)));
            }
        }
        return merged(zones);
    };
    let clips = timeline
        .tracks()
        .iter()
        .flat_map(|lane| lane.clips().values())
        .filter(|clip| clip.media == media && clip.enabled && !clip.freeze);
    for clip in clips {
        for (frame, areas) in &track.frames {
            let during = shown(track.fps, *frame).and_then(|during| placed(clip, during));
            if let Some(during) = during {
                zones.extend(areas.iter().map(|area| zone(*area, Some(clip.id), during)));
            }
        }
    }
    merged(zones)
}

/// L'intervalle de l'image `frame` à `fps` images par seconde.
fn shown(fps: Timecode, frame: u64) -> Option<TimeRange> {
    let den = u32::try_from(fps.num()).ok()?;
    let step = Timecode::new(fps.den().get().into(), den).ok()?;
    let start = step.checked_mul(i64::try_from(frame).ok()?).ok()?;
    TimeRange::new(start, step).ok()
}

/// L'intervalle de la timeline où `clip` montre `during`, temps de son
/// média ; `None` hors de sa source.
fn placed(clip: &Clip, during: TimeRange) -> Option<TimeRange> {
    let source = clip.source;
    let from = during.start().max(source.start());
    let to = during.end().min(source.end());
    if to <= from {
        return None;
    }
    // Un clip à l'envers lit sa source depuis la fin.
    let (early, late) = if clip.reverse {
        (
            source.end().checked_sub(to).ok()?,
            source.end().checked_sub(from).ok()?,
        )
    } else {
        (
            from.checked_sub(source.start()).ok()?,
            to.checked_sub(source.start()).ok()?,
        )
    };
    let start = clip
        .position
        .checked_add(early.checked_div(clip.speed).ok()?)
        .ok()?;
    let end = clip
        .position
        .checked_add(late.checked_div(clip.speed).ok()?)
        .ok()?;
    TimeRange::new(start, end.checked_sub(start).ok()?).ok()
}

/// Une zone le temps `during`.
const fn zone(area: Area, clip: Option<ClipId>, during: TimeRange) -> Avoid {
    Avoid {
        area,
        clip,
        during: Some(during),
    }
}

/// `zones`, les voisines de même cadre et de même plan jointes.
fn merged(mut zones: Vec<Avoid>) -> Vec<Avoid> {
    zones.sort_by_key(|zone| {
        let Area { x, y, w, h } = zone.area;
        let start = zone.during.map(|during| during.start());
        (zone.clip, x, y, w, h, start)
    });
    let mut joined: Vec<Avoid> = Vec::with_capacity(zones.len());
    for zone in zones {
        if let Some(last) = joined.last_mut()
            && let Some(grown) = joint(last, &zone)
        {
            last.during = Some(grown);
            continue;
        }
        joined.push(zone);
    }
    joined
}

/// L'intervalle de `last` prolongé de celui de `next`, s'ils sont le même
/// cadre du même plan et se touchent.
fn joint(last: &Avoid, next: &Avoid) -> Option<TimeRange> {
    let (before, after) = (last.during?, next.during?);
    let touching = before.end() == after.start();
    if last.area != next.area || last.clip != next.clip || !touching {
        return None;
    }
    TimeRange::new(
        before.start(),
        after.end().checked_sub(before.start()).ok()?,
    )
    .ok()
}

#[cfg(test)]
mod tests;
