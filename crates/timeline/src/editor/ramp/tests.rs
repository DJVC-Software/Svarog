//! La rampe de vitesse : ses morceaux, sa durée, ce qu'elle décale, et le
//! pas unique qui la défait.

use crate::clip::Clip;
use crate::editor::kind::EditKind;
use crate::editor::tests::{editor, placed, seconds, seconds_at, shape};
use crate::editor::{Editor, SpeedRamp};
use crate::error::Error;
use crate::ids::TrackId;
use crate::ratio::Ratio;
use crate::timecode::Timecode;

type TestResult = Result<(), Box<dyn std::error::Error>>;

/// Les clips de la piste `track`, dans l'ordre du temps.
fn row(editor: &Editor, track: TrackId) -> Vec<Clip> {
    editor
        .timeline()
        .track(track)
        .map(|track| track.clips().values().cloned().collect())
        .unwrap_or_default()
}

/// Un clip de cinq secondes posé à zéro, suivi d'un autre à 5 s.
fn staged() -> Result<(Editor, TrackId, Clip), Error> {
    let mut editor = editor()?;
    let (track, clip) = placed(&mut editor, 0, 5)?;
    let next = seconds_at(&mut editor, 5, 1)?;
    editor.add_clip(track, next)?;
    Ok((editor, track, clip))
}

#[test]
fn a_rising_ramp_plays_five_pieces_from_half_to_double_speed_and_the_duration_follows() -> TestResult
{
    let (mut editor, track, clip) = staged()?;
    let pieces = editor.ramp(clip.id, SpeedRamp::Rising)?;
    assert_eq!(pieces.len(), 5);
    let clips = row(&editor, track);
    // Une seconde de source par morceau, jouée ½, ¾, 1, 1½ et 2 fois plus
    // vite : 2, 4/3, 1, 2/3 et 1/2 s, chacune ramenée au nombre entier de
    // trames de 25 i/s le plus proche — 50, 33, 25, 17 et 13 —, la
    // vitesse exacte en découlant.
    let frames: Vec<Timecode> = clips
        .iter()
        .take(5)
        .map(|c| c.timeline_range().map(|r| r.duration()))
        .collect::<Result<_, _>>()?;
    let wanted = [50, 33, 25, 17, 13].map(|n| Timecode::new(n, 25));
    assert_eq!(frames, wanted.into_iter().collect::<Result<Vec<_>, _>>()?);
    assert_eq!(clips[1].speed, Ratio::new(25, 33)?);
    let end = clips[4].timeline_range()?.end();
    assert_eq!(end, Timecode::new(138, 25)?, "5,52 s");
    assert_eq!(clips[5].position, end, "ce qui suit recule d'autant");
    let sources: Vec<_> = clips.iter().take(5).map(|c| c.source.start()).collect();
    assert_eq!(sources, (0..5).map(seconds).collect::<Result<Vec<_>, _>>()?);
    Ok(())
}

#[test]
fn a_montage_ramp_is_slow_fast_slow() -> TestResult {
    let (mut editor, track, clip) = staged()?;
    editor.ramp(clip.id, SpeedRamp::Montage)?;
    let speeds: Vec<Ratio> = row(&editor, track)
        .iter()
        .take(5)
        .map(|c| c.speed)
        .collect();
    // Une seconde de source à 2 fois : ½ s, 12,5 trames, arrondies à 13.
    let wanted = [(1, 2), (1, 1), (25, 13), (1, 1), (1, 2)];
    for (speed, (num, den)) in speeds.iter().zip(wanted) {
        assert_eq!(*speed, Ratio::new(num, den)?);
    }
    Ok(())
}

#[test]
fn a_ramp_is_one_step_that_undo_takes_back_whole() -> TestResult {
    let (mut editor, _, clip) = staged()?;
    let before = shape(editor.timeline());
    let rank = editor.history_position();
    editor.ramp(clip.id, SpeedRamp::Falling)?;
    assert_eq!(editor.history_position(), rank + 1);
    assert_eq!(editor.undo()?, EditKind::SetRamp);
    assert_eq!(shape(editor.timeline()), before);
    Ok(())
}

#[test]
fn a_reversed_clip_ramps_from_the_end_of_its_source() -> TestResult {
    let (mut editor, track, clip) = staged()?;
    editor.set_reverse(clip.id, true)?;
    editor.ramp(clip.id, SpeedRamp::Rising)?;
    let clips = row(&editor, track);
    let first = &clips[0];
    assert!(first.reverse);
    assert_eq!(
        first.source.start(),
        seconds(4)?,
        "la piste lit la fin d'abord"
    );
    assert_eq!(clips[4].source.start(), seconds(0)?);
    Ok(())
}

#[test]
fn a_ramp_on_a_locked_track_writes_nothing() -> TestResult {
    let (mut editor, track, clip) = staged()?;
    editor.set_locked(track, true)?;
    let before = shape(editor.timeline());
    let refused = editor.ramp(clip.id, SpeedRamp::Rising);
    assert!(
        matches!(refused, Err(Error::TrackLocked { .. })),
        "{refused:?}"
    );
    assert_eq!(shape(editor.timeline()), before);
    Ok(())
}
