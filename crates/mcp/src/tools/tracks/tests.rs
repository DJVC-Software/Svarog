//! Les deux désignations d'une piste, et leurs refus de forme.

use std::num::NonZeroU32;

use svarog_timeline::{FrameRate, TimelineSettings, TrackKind};

use crate::testing::TestResult;

use super::*;

/// Une timeline vide, à 25 i/s.
fn timeline() -> Result<Timeline, Box<dyn std::error::Error>> {
    let base = NonZeroU32::new(48_000).ok_or("base nulle")?;
    let settings = TimelineSettings::new(base, FrameRate::new(25, 1)?, (1080, 1920))?;
    Ok(Timeline::new(settings))
}

#[test]
fn a_name_resolves_to_the_track_that_carries_it() -> TestResult {
    let mut timeline = timeline()?;
    let voice = timeline.add_track(TrackKind::Audio, "Voix")?;
    let named = TrackRef::read(None, Some("Voix".to_owned()), TRACK)?;
    assert_eq!(named.resolve(&timeline)?, voice);
    Ok(())
}

#[test]
fn an_identifier_still_reads_as_before() -> TestResult {
    let read = TrackRef::read(Some("12"), None, TRACK)?;
    assert_eq!(read, TrackRef::Id(ids::read("12", "track_id")?));
    let refused = TrackRef::read(Some("Voix"), None, TRACK)
        .err()
        .ok_or("admis")?;
    assert_eq!(refused.code, "invalid_id");
    Ok(())
}

#[test]
fn both_fields_are_refused_as_exclusive() -> TestResult {
    let refused = TrackRef::read(Some("1"), Some("Voix".to_owned()), TRACK)
        .err()
        .ok_or("admis")?;
    assert_eq!(refused.code, "exclusive_params");
    assert_eq!(refused.details, Some(json!({ "parameter": "track" })));
    Ok(())
}

#[test]
fn neither_field_is_refused_as_a_missing_track() -> TestResult {
    let refused = TrackRef::read(None, None, TRACK).err().ok_or("admis")?;
    assert_eq!(refused.code, "missing_track");
    assert_eq!(refused.details, Some(json!({ "parameter": "track_id" })));
    Ok(())
}
