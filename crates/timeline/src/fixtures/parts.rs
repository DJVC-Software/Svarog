//! Les pièces communes des fixtures : les réglages, un clip simple, la
//! coupe entre deux clips, la piste de titres.
//!
//! Chaque pièce tire ses identifiants de la timeline qu'elle écrit, comme
//! la timeline de référence de la sérialisation (`timeline/reference.rs`) :
//! une fixture construite deux fois porte les mêmes identifiants.

use std::num::NonZeroU32;

use crate::anchor::Anchor;
use crate::clip::Clip;
use crate::color::Rgba;
use crate::error::Error;
use crate::frame_rate::FrameRate;
use crate::ids::TrackId;
use crate::range::TimeRange;
use crate::ratio::Ratio;
use crate::text_layer::TextLayer;
use crate::text_style::{Align, Outline, TextStyle};
use crate::timecode::Timecode;
use crate::timeline::{Timeline, TimelineSettings};
use crate::track::TrackKind;

/// Timeline vide en 1080p à 25 i/s sur une base de 48 kHz.
pub(super) fn timeline() -> Result<Timeline, Error> {
    let time_base = NonZeroU32::new(48_000).ok_or(Error::ZeroDenominator)?;
    let settings = TimelineSettings::new(time_base, FrameRate::FPS_25, (1_920, 1_080))?;
    Ok(Timeline::new(settings))
}

/// `n` secondes.
pub(super) fn seconds(n: i64) -> Result<Timecode, Error> {
    Timecode::new(n, 1)
}

/// Clip actif à vitesse normale : `duration` de source depuis zéro, d'un
/// média à lui, posé à `at`, aux identifiants de la timeline.
pub(super) fn clip(
    timeline: &mut Timeline,
    at: Timecode,
    duration: Timecode,
) -> Result<Clip, Error> {
    Ok(Clip {
        id: timeline.fresh()?,
        media: timeline.fresh()?,
        source: TimeRange::new(seconds(0)?, duration)?,
        position: at,
        speed: Ratio::default(),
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

/// Piste vidéo « V1 » et ses deux clips bout à bout : 2 s en `[0, 2)`,
/// 3 s en `[2, 5)`, une coupe en 2 s, l'entrant lisant sa source depuis
/// `in_point`.
///
/// Le point d'entrée est un paramètre parce qu'un fondu en a besoin : le
/// mélange est à cheval sur la coupe
/// ([`Transition::footprint`](crate::Transition::footprint)) et prend
/// donc à l'entrant du matériau **avant** son point d'entrée. Une source
/// qui commence à zéro n'en a aucun.
pub(super) fn cut_from(timeline: &mut Timeline, in_point: Timecode) -> Result<TrackId, Error> {
    let video = timeline.add_track(TrackKind::Video, "V1")?;
    let first = clip(timeline, seconds(0)?, seconds(2)?)?;
    let mut second = clip(timeline, seconds(2)?, seconds(3)?)?;
    second.source = TimeRange::new(in_point, seconds(3)?)?;
    timeline.add_clip(video, first)?;
    timeline.add_clip(video, second)?;
    Ok(video)
}

/// [`cut_from`] depuis le début de la source.
pub(super) fn cut(timeline: &mut Timeline) -> Result<TrackId, Error> {
    cut_from(timeline, seconds(0)?)
}

/// Calque `content` visible sur `range`, en blanc à 48 px, centré dans
/// l'image.
fn layer(timeline: &mut Timeline, range: TimeRange, content: &str) -> Result<TextLayer, Error> {
    let style = TextStyle {
        font_family: "DejaVu Sans".to_owned(),
        size_px: 48,
        color: Rgba {
            r: 255,
            g: 255,
            b: 255,
            a: 255,
        },
        outline: None,
        background: None,
        align: Align::Center,
        finish: crate::Finish::default(),
    };
    TextLayer::new(timeline.fresh()?, range, content, style)
}

/// Piste texte « Titres » au sommet de la pile : un titre centré en
/// `[0, 2)` et un tiers inférieur contouré de noir en `[2, 5)`.
pub(super) fn titles(timeline: &mut Timeline) -> Result<TrackId, Error> {
    let text = timeline.add_track(TrackKind::Text, "Titres")?;
    let title = layer(timeline, TimeRange::new(seconds(0)?, seconds(2)?)?, "Titre")?;
    let mut lower_third = layer(
        timeline,
        TimeRange::new(seconds(2)?, seconds(3)?)?,
        "Tiers inférieur",
    )?;
    lower_third.anchor = Anchor::BottomCenter;
    lower_third.set_position(Ratio::HALF, Ratio::new(9, 10)?)?;
    lower_third.style.outline = Some(Outline {
        color: Rgba {
            r: 0,
            g: 0,
            b: 0,
            a: 255,
        },
        width_px: 2,
    });
    let titles = timeline
        .track_mut(text)
        .ok_or(Error::UnknownTrack { track: text })?;
    titles.add_layer(title)?;
    titles.add_layer(lower_third)?;
    Ok(text)
}
