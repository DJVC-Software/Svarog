use std::error::Error as StdError;

use super::*;

type TestResult = Result<(), Box<dyn StdError>>;

#[test]
fn a_duration_from_a_tenth_to_two_seconds_is_kept() -> TestResult {
    for (num, den) in [(1, 10), (1, 2), (2, 1)] {
        let duration = Timecode::new(num, den)?;
        assert_eq!(
            Animation::new(AnimationKind::Fade, duration)?.duration(),
            duration
        );
    }
    Ok(())
}

#[test]
fn a_duration_outside_a_tenth_to_two_seconds_is_refused() -> TestResult {
    for (num, den) in [(0, 1), (1, 20), (201, 100)] {
        let refused = Animation::new(AnimationKind::Fade, Timecode::new(num, den)?);
        assert!(
            matches!(refused, Err(Error::Text(TextError::MotionDuration { .. }))),
            "{num}/{den}"
        );
    }
    Ok(())
}

#[test]
fn a_file_cannot_bring_a_duration_outside_the_bounds() {
    let read = serde_json::from_str::<Animation>(r#"{"kind":"fade","duration":"3/1"}"#);
    assert!(read.is_err());
}

#[test]
fn a_move_is_written_with_its_kind_in_snake_case_and_its_duration() -> TestResult {
    let slide = Animation::new(AnimationKind::SlideUp, Animation::usual(AnimationKind::Pop))?;
    assert_eq!(
        serde_json::to_string(&slide)?,
        r#"{"kind":"slide_up","duration":"3/25"}"#
    );
    Ok(())
}

#[test]
fn the_pop_lasts_twelve_hundredths_and_the_others_half_a_second() -> TestResult {
    assert_eq!(
        Animation::usual(AnimationKind::Pop),
        Timecode::new(12, 100)?
    );
    assert_eq!(
        Animation::usual(AnimationKind::Typewriter),
        Timecode::new(1, 2)?
    );
    Ok(())
}

#[test]
fn a_still_motion_is_written_as_nothing() -> TestResult {
    assert!(TextMotion::default().is_still());
    assert_eq!(serde_json::to_string(&TextMotion::default())?, "{}");
    Ok(())
}

#[test]
fn the_usual_pop_is_three_whole_frames_at_24_frames_per_second() -> TestResult {
    let pop = Animation::usual_at(AnimationKind::Pop, crate::FrameRate::FPS_24);
    assert_eq!(pop, Timecode::new(1, 8)?);
    let fade = Animation::usual_at(AnimationKind::Fade, crate::FrameRate::FPS_24);
    assert_eq!(fade, Timecode::new(1, 2)?);
    Ok(())
}

#[test]
fn the_usual_pop_is_four_whole_frames_at_30_frames_per_second() -> TestResult {
    let pop = Animation::usual_at(AnimationKind::Pop, crate::FrameRate::FPS_30);
    assert_eq!(pop, Timecode::new(2, 15)?);
    assert_eq!(pop.frames_at(crate::FrameRate::FPS_30)?, 4);
    Ok(())
}
