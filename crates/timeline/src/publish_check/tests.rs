use std::num::NonZeroU32;

use super::*;
use crate::clip::Clip;
use crate::color::Rgba;
use crate::frame_rate::FrameRate;
use crate::ids::TrackId;
use crate::media_ref::MediaRef;
use crate::ratio::Ratio;
use crate::text_layer::TextLayer;
use crate::text_style::{Align, TextStyle};
use crate::timeline::TimelineSettings;

mod lift;
mod origin;
mod repost;
mod zone;

pub(super) type TestResult = Result<(), Box<dyn std::error::Error>>;

/// `tenths` dixièmes de seconde.
pub(super) fn at(tenths: i64) -> Result<Timecode, Error> {
    Timecode::new(tenths, 10)
}

/// Une timeline verticale à 25 i/s, sans piste.
pub(super) fn timeline() -> Result<Timeline, Error> {
    let base = NonZeroU32::new(48_000).ok_or(Error::ZeroDenominator)?;
    let settings = TimelineSettings::new(base, FrameRate::FPS_25, (1_080, 1_920))?;
    Ok(Timeline::new(settings))
}

/// Un clip de `media` sur `[from, to)`, en dixièmes, posé sur `track`.
pub(super) fn lay(
    timeline: &mut Timeline,
    track: TrackId,
    media: MediaId,
    (from, to): (i64, i64),
) -> Result<ClipId, Error> {
    let media = MediaRef {
        id: media,
        duration: at(6_000)?,
        has_video: true,
        audio_channels: 2,
        frame_rate: None,
    };
    let source = TimeRange::new(Timecode::ZERO, at(to - from)?)?;
    let clip = Clip::new(timeline.fresh()?, &media, source, at(from)?)?;
    let id = clip.id;
    timeline.add_clip(track, clip)?;
    Ok(id)
}

/// Un titre `content` sur `[from, to)`, en dixièmes, posé à `(x, y)` en
/// pour cent de l'image.
pub(super) fn title(
    timeline: &mut Timeline,
    track: TrackId,
    (from, to): (i64, i64),
    (content, x, y): (&str, i64, i64),
) -> Result<LayerId, Error> {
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
    let range = TimeRange::new(at(from)?, at(to - from)?)?;
    let mut layer = TextLayer::new(timeline.fresh()?, range, content, style)?;
    layer.set_position(Ratio::new(x, 100)?, Ratio::new(y, 100)?)?;
    let id = layer.id;
    timeline.add_layer(track, layer)?;
    Ok(id)
}

/// Le conseil de `topic` pour `network`, sans sous-titres ni médias.
pub(super) fn advice(
    timeline: &Timeline,
    brief: &Brief<'_>,
    topic: Topic,
) -> Result<Tip, Box<dyn std::error::Error>> {
    let tips = advise(timeline, brief)?;
    Ok(tips
        .into_iter()
        .find(|tip| tip.topic == topic)
        .ok_or("conseil")?)
}

pub(super) fn brief(network: Network) -> Brief<'static> {
    Brief {
        network,
        cues: &[],
        sources: &[],
        keyword: None,
        caption: None,
        avoid: &[],
        subtitles: None,
        published: None,
    }
}

#[test]
fn every_topic_is_advised_once_in_a_fixed_order() -> TestResult {
    let tips = advise(&timeline()?, &brief(Network::TikTok))?;
    let topics: Vec<Topic> = tips.iter().map(|tip| tip.topic).collect();
    assert_eq!(
        topics,
        [
            Topic::Opening,
            Topic::SilentText,
            Topic::Keyword,
            Topic::Duration,
            Topic::Loop,
            Topic::SafeZone,
            Topic::Watermark,
            Topic::Originality,
            Topic::AiLabel,
        ]
    );
    Ok(())
}

#[test]
fn a_title_before_the_first_second_opens_the_video() -> TestResult {
    let mut timeline = timeline()?;
    let text = timeline.add_track(TrackKind::Text, "Titres")?;
    let layer = title(&mut timeline, text, (4, 20), ("Le secret", 50, 50))?;
    let tip = advice(&timeline, &brief(Network::TikTok), Topic::Opening)?;
    assert_eq!(tip.verdict, Verdict::Good);
    assert_eq!(tip.layers, [layer]);
    assert_eq!(tip.at, at(4)?);
    Ok(())
}

#[test]
fn a_silent_and_textless_first_second_is_to_review() -> TestResult {
    let mut timeline = timeline()?;
    let text = timeline.add_track(TrackKind::Text, "Titres")?;
    title(&mut timeline, text, (16, 30), ("Trop tard", 50, 50))?;
    let tip = advice(&timeline, &brief(Network::TikTok), Topic::Opening)?;
    assert_eq!(tip.verdict, Verdict::Review);
    assert_eq!(tip.at, Timecode::ZERO);
    Ok(())
}

#[test]
fn a_voice_from_the_start_opens_the_video() -> TestResult {
    let mut timeline = timeline()?;
    let voice = timeline.add_track(TrackKind::Audio, "Voix")?;
    let media = timeline.fresh()?;
    let clip = lay(&mut timeline, voice, media, (0, 40))?;
    let tip = advice(&timeline, &brief(Network::TikTok), Topic::Opening)?;
    assert_eq!(tip.verdict, Verdict::Good);
    assert_eq!(tip.clips, [clip]);
    Ok(())
}

#[test]
fn a_voice_without_subtitles_points_at_its_first_line() -> TestResult {
    let mut timeline = timeline()?;
    let voice = timeline.add_track(TrackKind::Audio, "Voix")?;
    let media = timeline.fresh()?;
    let clip = lay(&mut timeline, voice, media, (20, 40))?;
    let tip = advice(&timeline, &brief(Network::Reels), Topic::SilentText)?;
    assert_eq!(tip.verdict, Verdict::Review);
    assert_eq!((tip.at, tip.clips), (at(20)?, vec![clip]));
    let cues = [Cue {
        span: TimeRange::new(at(20)?, at(20)?)?,
        text: "Bonjour".to_owned(),
    }];
    let subtitled = Brief {
        cues: &cues,
        ..brief(Network::Reels)
    };
    assert_eq!(
        advice(&timeline, &subtitled, Topic::SilentText)?.verdict,
        Verdict::Good
    );
    Ok(())
}

#[test]
fn a_keyword_is_unknown_until_given() -> TestResult {
    let tip = advice(&timeline()?, &brief(Network::TikTok), Topic::Keyword)?;
    assert_eq!(tip.verdict, Verdict::Unknown);
    Ok(())
}

#[test]
fn a_keyword_written_early_and_in_the_caption_is_good() -> TestResult {
    let mut timeline = timeline()?;
    let cues = [Cue {
        span: TimeRange::new(at(12)?, at(10)?)?,
        text: "Trois astuces de CAFÉ".to_owned(),
    }];
    let text = timeline.add_track(TrackKind::Text, "Titres")?;
    title(&mut timeline, text, (40, 50), ("café encore", 50, 50))?;
    let given = Brief {
        cues: &cues,
        keyword: Some("café"),
        caption: Some("Mon café du matin #café"),
        ..brief(Network::TikTok)
    };
    let tip = advice(&timeline, &given, Topic::Keyword)?;
    assert_eq!((tip.verdict, tip.at), (Verdict::Good, at(12)?));
    let uncaptioned = Brief {
        caption: Some("Mon matin"),
        ..given
    };
    assert_eq!(
        advice(&timeline, &uncaptioned, Topic::Keyword)?.verdict,
        Verdict::Review
    );
    Ok(())
}

#[test]
fn a_keyword_written_only_after_three_seconds_is_to_review() -> TestResult {
    let mut timeline = timeline()?;
    let text = timeline.add_track(TrackKind::Text, "Titres")?;
    title(&mut timeline, text, (40, 50), ("café", 50, 50))?;
    let given = Brief {
        keyword: Some("café"),
        caption: Some("café"),
        ..brief(Network::TikTok)
    };
    assert_eq!(
        advice(&timeline, &given, Topic::Keyword)?.verdict,
        Verdict::Review
    );
    Ok(())
}

#[test]
fn the_duration_is_judged_against_the_usual_range_of_the_network() -> TestResult {
    let mut timeline = timeline()?;
    let video = timeline.add_track(TrackKind::Video, "V1")?;
    let media = timeline.fresh()?;
    lay(&mut timeline, video, media, (0, 750))?;
    assert_eq!(
        advice(&timeline, &brief(Network::Reels), Topic::Duration)?.verdict,
        Verdict::Good
    );
    let tip = advice(&timeline, &brief(Network::TikTok), Topic::Duration)?;
    assert_eq!((tip.verdict, tip.at), (Verdict::Review, at(600)?));
    assert!(tip.note.contains("sans valeur officielle"), "{}", tip.note);
    Ok(())
}

#[test]
fn an_ending_on_the_opening_shot_loops() -> TestResult {
    let mut timeline = timeline()?;
    let video = timeline.add_track(TrackKind::Video, "V1")?;
    let (shot, other) = (timeline.fresh()?, timeline.fresh()?);
    lay(&mut timeline, video, shot, (0, 20))?;
    lay(&mut timeline, video, other, (20, 40))?;
    let last = lay(&mut timeline, video, shot, (40, 60))?;
    let tip = advice(&timeline, &brief(Network::Shorts), Topic::Loop)?;
    assert_eq!((tip.verdict, tip.clips), (Verdict::Good, vec![last]));
    Ok(())
}

#[test]
fn a_title_at_the_bottom_is_hidden_by_the_interface_but_not_in_the_square() -> TestResult {
    let mut timeline = timeline()?;
    let text = timeline.add_track(TrackKind::Text, "Titres")?;
    title(&mut timeline, text, (0, 10), ("Au centre", 50, 50))?;
    let low = title(&mut timeline, text, (10, 20), ("En bas", 50, 90))?;
    let tip = advice(&timeline, &brief(Network::TikTok), Topic::SafeZone)?;
    assert_eq!((tip.verdict, tip.layers), (Verdict::Review, vec![low]));
    assert_eq!(
        advice(&timeline, &brief(Network::Square), Topic::SafeZone)?.verdict,
        Verdict::Good
    );
    Ok(())
}

#[test]
fn a_network_is_found_by_its_export_preset() {
    assert_eq!(Network::from_preset("square_1080"), Some(Network::Square));
    assert_eq!(Network::from_preset("youtube_1080p"), None);
}
