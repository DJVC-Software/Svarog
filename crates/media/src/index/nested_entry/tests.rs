use std::error::Error as StdError;
use std::num::NonZeroU32;

use svarog_timeline::{
    Clip, FrameRate, IdGen, MediaId, Nest, TimeRange, Timecode, Timeline, TimelineSettings,
    TrackKind,
};

use super::super::tests::one_entry;
use super::*;

type TestResult = Result<(), Box<dyn StdError>>;

pub(in crate::index) fn settings(width: u32) -> Result<TimelineSettings, Box<dyn StdError>> {
    let base = NonZeroU32::new(48_000).ok_or("base nulle")?;
    Ok(TimelineSettings::new(
        base,
        FrameRate::FPS_25,
        (width, 720),
    )?)
}

/// Le contenu d'un bloc : `seconds` secondes du média `media` de l'index.
pub(in crate::index) fn content(
    index: &MediaIndex,
    media: MediaId,
    seconds: i64,
) -> Result<Nest, Box<dyn StdError>> {
    let mut timeline = Timeline::new(settings(1280)?);
    let track = timeline.add_track(TrackKind::Video, "V1")?;
    let reference = index.media_ref(media).ok_or("média inconnu")?;
    let source = TimeRange::new(Timecode::ZERO, Timecode::new(seconds, 1)?)?;
    let clip = Clip::new(timeline.fresh()?, &reference, source, Timecode::ZERO)?;
    let id = clip.id;
    timeline.add_clip(track, clip)?;
    Ok(timeline.nest_plan(&[id])?.nest().clone())
}

#[test]
fn a_posed_block_is_named_by_its_rank_and_promised_to_the_timeline() -> TestResult {
    let (mut index, media) = one_entry()?;
    let nest = content(&index, media, 2)?;
    let mut ids = IdGen::new();
    let _: MediaId = ids.fresh()?;
    let block = index.pose_nest(&mut ids, nest, FrameRate::FPS_25)?;
    assert_eq!(
        index.nested(block).map(|nested| nested.name.as_str()),
        Some("Bloc 1")
    );
    let promised = index
        .catalog()
        .get(block)
        .copied()
        .ok_or("absent du catalogue")?;
    assert_eq!(promised.duration, Timecode::new(2, 1)?);
    assert!(promised.has_video);
    assert_eq!(index.media_ref(block), Some(promised));
    Ok(())
}

#[test]
fn the_key_follows_the_settings_and_waits_for_every_cited_file() -> TestResult {
    let (mut index, media) = one_entry()?;
    let nest = content(&index, media, 2)?;
    let mut ids = IdGen::new();
    let _: MediaId = ids.fresh()?;
    let block = index.pose_nest(&mut ids, nest, FrameRate::FPS_25)?;
    let key = index.nest_key(block, settings(1280)?).ok_or("sans clé")?;
    assert_eq!(key.len(), KEY_LENGTH);
    assert_eq!(
        index.nest_key(block, settings(1280)?),
        Some(key.clone()),
        "stable"
    );
    assert_ne!(
        index.nest_key(block, settings(640)?),
        Some(key),
        "les réglages comptent"
    );
    index.entries.remove(&media);
    assert_eq!(
        index.nest_key(block, settings(1280)?),
        None,
        "un média cité manque"
    );
    assert_eq!(index.nest_key(media, settings(1280)?), None, "pas un bloc");
    Ok(())
}

#[test]
fn an_index_with_a_block_is_read_back_as_written() -> TestResult {
    let (mut index, media) = one_entry()?;
    let nest = content(&index, media, 2)?;
    let mut ids = IdGen::new();
    let _: MediaId = ids.fresh()?;
    index.pose_nest(&mut ids, nest, FrameRate::FPS_25)?;
    let json = serde_json::to_value(&index)?;
    assert!(json.get("nested").is_some());
    assert_eq!(serde_json::from_value::<MediaIndex>(json)?, index);
    let (plain, _) = one_entry()?;
    let json = serde_json::to_value(&plain)?;
    assert!(json.get("nested").is_none(), "sans bloc, rien ne s'écrit");
    Ok(())
}
