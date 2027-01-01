//! La timeline de référence des tests : ce que le domaine sait représenter,
//! construit en code, pour l'aller-retour et l'instantané de sa forme écrite
//! (`serialize.rs`).
//!
//! Trois pistes — vidéo, avec trois clips à trois vitesses dont un
//! désactivé et un fondu sur une coupe ; audio, avec le son du clip
//! accéléré, lié à lui ; texte, verrouillée, avec un tiers inférieur
//! contouré —, deux marqueurs dont un annoté, deux régions qui se
//! chevauchent, seize identifiants servis.

use crate::anchor::Anchor;
use crate::clip::Clip;
use crate::color::Rgba;
use crate::error::Error;
use crate::ids::TrackId;
use crate::marker::{Marker, MarkerColor};
use crate::range::TimeRange;
use crate::ratio::Ratio;
use crate::region::{Region, RegionKind};
use crate::text_style::Outline;
use crate::timecode::Timecode;
use crate::timeline::Timeline;
use crate::timeline::tests::timeline;
use crate::track::tests::layer_at;
use crate::track::{Track, TrackKind};
use crate::transition::{Transition, TransitionKind};

fn track_mut(timeline: &mut Timeline, id: TrackId) -> Result<&mut Track, Error> {
    timeline
        .track_mut(id)
        .ok_or(Error::UnknownTrack { track: id })
}

fn range(start: (i64, u32), duration: (i64, u32)) -> Result<TimeRange, Error> {
    TimeRange::new(
        Timecode::new(start.0, start.1)?,
        Timecode::new(duration.0, duration.1)?,
    )
}

/// Clip actif de `source`, posé à `position` à la vitesse `speed`, aux
/// identifiants de la timeline.
fn clip(
    timeline: &mut Timeline,
    source: TimeRange,
    position: Timecode,
    speed: Ratio,
) -> Result<Clip, Error> {
    Ok(Clip {
        id: timeline.fresh()?,
        media: timeline.fresh()?,
        source,
        position,
        speed,
        enabled: true,
        volume: crate::Volume::UNITY,
        fade_in: crate::Timecode::ZERO,
        fade_out: crate::Timecode::ZERO,
        pan: crate::Pan::CENTER,
        effects: crate::ClipEffects::NEUTRAL,
        transform: crate::Transform::IDENTITY,
        color: crate::ColorGrade::NEUTRAL,
        motion: crate::Motion::STILL,
        video_effects: crate::VideoEffects::NEUTRAL,
        reverse: false,
        freeze: false,
        extension_effects: Vec::new(),
        stabilization: crate::Stabilization::OFF,
    })
}

/// Piste vidéo : trois clips à trois vitesses — normal en `[0, 2)`,
/// accéléré en `[2, 3)`, ralenti et désactivé en `[4, 6)` — et un fondu
/// sur la coupe en 2 s.
fn video_track(timeline: &mut Timeline) -> Result<(TrackId, Clip), Error> {
    let video = timeline.add_track(TrackKind::Video, "V1")?;
    let normal = clip(
        timeline,
        range((0, 1), (2, 1))?,
        Timecode::new(0, 1)?,
        Ratio::new(1, 1)?,
    )?;
    let fast = clip(
        timeline,
        range((1, 2), (3, 2))?,
        Timecode::new(2, 1)?,
        Ratio::new(3, 2)?,
    )?;
    let mut slow = clip(
        timeline,
        range((0, 1), (1, 1))?,
        Timecode::new(4, 1)?,
        Ratio::new(1, 2)?,
    )?;
    slow.enabled = false;
    for clip in [normal, fast.clone(), slow] {
        timeline.add_clip(video, clip)?;
    }
    let fade = Transition {
        kind: TransitionKind::CrossFade,
        duration: Timecode::new(1, 2)?,
    };
    track_mut(timeline, video)?.set_transition(Timecode::new(2, 1)?, fade)?;
    Ok((video, fast))
}

/// Piste audio : le son du clip accéléré, même média, même source, même
/// vitesse, sous lui ; les deux sont liés.
fn audio_track(timeline: &mut Timeline, fast: &Clip) -> Result<TrackId, Error> {
    let audio = timeline.add_track(TrackKind::Audio, "A1")?;
    let sound = Clip {
        id: timeline.fresh()?,
        ..fast.clone()
    };
    timeline.add_clip(audio, sound.clone())?;
    timeline.link(&[fast.id, sound.id])?;
    Ok(audio)
}

/// Piste texte verrouillée : un tiers inférieur contouré, visible de 1 s
/// à 3 s.
fn text_track(timeline: &mut Timeline) -> Result<TrackId, Error> {
    let text = timeline.add_track(TrackKind::Text, "Titres")?;
    let mut layer = layer_at(&mut timeline.ids, 1, 2)?;
    layer.style.outline = Some(Outline {
        color: Rgba {
            r: 0,
            g: 0,
            b: 0,
            a: 255,
        },
        width_px: 2,
    });
    layer.anchor = Anchor::BottomCenter;
    layer.set_position(Ratio::HALF, Ratio::new(9, 10)?)?;
    let titles = track_mut(timeline, text)?;
    titles.locked = true;
    titles.add_layer(layer)?;
    Ok(text)
}

/// Deux marqueurs, dont un annoté.
fn mark(timeline: &mut Timeline) -> Result<(), Error> {
    let marker = |timeline: &mut Timeline, at, label: &str, color| -> Result<Marker, Error> {
        Ok(Marker {
            id: timeline.fresh()?,
            at,
            label: label.to_owned(),
            color,
            note: None,
        })
    };
    let mut voice = marker(
        timeline,
        Timecode::new(1, 1)?,
        "Vérifier la voix",
        MarkerColor::Red,
    )?;
    voice.note = Some("Débit trop rapide".to_owned());
    timeline.markers_mut().insert(voice)?;
    let title = marker(timeline, Timecode::new(5, 2)?, "Titre", MarkerColor::Blue)?;
    timeline.markers_mut().insert(title)
}

/// Deux régions qui se chevauchent : un chapitre et un passage à revoir.
fn delimit(timeline: &mut Timeline) -> Result<(), Error> {
    let region = |timeline: &mut Timeline, range, label: &str, kind| -> Result<Region, Error> {
        Ok(Region {
            id: timeline.fresh()?,
            range,
            label: label.to_owned(),
            kind,
        })
    };
    let intro = region(
        timeline,
        range((0, 1), (3, 1))?,
        "Introduction",
        RegionKind::Chapter,
    )?;
    timeline.regions_mut().insert(intro)?;
    let review = region(
        timeline,
        range((2, 1), (2, 1))?,
        "À revoir",
        RegionKind::Review,
    )?;
    timeline.regions_mut().insert(review)
}

/// La timeline de référence : trois pistes, quatre clips à trois
/// vitesses dont deux liés, un calque, une transition, deux marqueurs,
/// deux régions, seize identifiants servis. Rend aussi le clip accéléré.
pub(super) fn reference() -> Result<(Timeline, Clip), Error> {
    let mut timeline = timeline()?;
    let (_, fast) = video_track(&mut timeline)?;
    audio_track(&mut timeline, &fast)?;
    text_track(&mut timeline)?;
    mark(&mut timeline)?;
    delimit(&mut timeline)?;
    timeline.check_invariants()?;
    Ok((timeline, fast))
}
