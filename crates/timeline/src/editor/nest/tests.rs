use crate::editor::tests::{editor, seconds_at};
use crate::error::{Error, NestError};
use crate::frame_rate::FrameRate;
use crate::ids::MediaId;
use crate::ratio::Ratio;
use crate::track::TrackKind;

use super::*;

type TestResult = Result<(), Error>;

/// Deux clips vidéo sur deux pistes, et le bloc qu'ils forment.
fn nested(editor: &mut Editor) -> Result<(ClipId, Nest), Error> {
    let v1 = editor.add_track(TrackKind::Video, "V1")?;
    let v2 = editor.add_track(TrackKind::Video, "V2")?;
    let low = seconds_at(editor, 0, 2)?;
    let high = seconds_at(editor, 1, 2)?;
    let clips = [low.id, high.id];
    editor.add_clip(v1, low)?;
    editor.add_clip(v2, high)?;
    let plan = editor.timeline().nest_plan(&clips)?;
    let media: MediaId = editor.fresh()?;
    let reference = plan.nest().media_ref(media, FrameRate::FPS_25);
    let block = editor.nest(&plan, &reference)?;
    Ok((block, plan.nest().clone()))
}

fn clip_count(editor: &Editor) -> usize {
    editor
        .timeline()
        .tracks()
        .iter()
        .map(|track| track.clips().len())
        .sum()
}

#[test]
fn nesting_is_one_step_that_undoes_back_to_the_clips() -> TestResult {
    let mut editor = editor()?;
    let (block, _) = nested(&mut editor)?;
    let rank = editor.history_position();
    assert_eq!(clip_count(&editor), 1);
    assert_eq!(editor.undo(), Ok(EditKind::Nest));
    assert_eq!(editor.history_position(), rank - 1, "un seul pas");
    assert_eq!(clip_count(&editor), 2);
    assert!(editor.timeline().clip(block).is_none());
    assert_eq!(editor.redo(), Ok(EditKind::Nest));
    assert!(
        editor.timeline().clip(block).is_some(),
        "le même bloc revient"
    );
    editor.timeline().check_invariants()
}

#[test]
fn unnesting_is_one_step_that_undoes_back_to_the_block() -> TestResult {
    let mut editor = editor()?;
    let (block, nest) = nested(&mut editor)?;
    let back = editor.unnest(block, &nest)?;
    assert_eq!(back.len(), 2);
    assert_eq!(editor.undo(), Ok(EditKind::Unnest));
    assert!(editor.timeline().clip(block).is_some());
    assert_eq!(clip_count(&editor), 1);
    editor.timeline().check_invariants()
}

#[test]
fn unnesting_a_faster_block_is_refused() -> TestResult {
    let mut editor = editor()?;
    let (block, nest) = nested(&mut editor)?;
    editor.set_speed(block, Ratio::new(3, 2)?)?;
    let rank = editor.history_position();
    assert_eq!(
        editor.unnest(block, &nest),
        Err(NestError::Retimed { clip: block }.into())
    );
    assert_eq!(editor.history_position(), rank, "aucun pas");
    Ok(())
}
