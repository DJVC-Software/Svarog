//! Ce que défaire et refaire rendent d'un clip activé, désactivé ou
//! ralenti, de son son réglé, et ce qu'une vitesse ou des fondus refusés
//! laissent derrière eux.

use crate::clip::Clip;
use crate::editor::tests::{editor, fade, placed, seconds, seconds_at, shape};
use crate::ids::TrackId;
use crate::volume::Volume;

use super::*;

type TestResult = Result<(), Error>;

/// Le clip `clip` tel que la piste `track` le porte.
fn read(editor: &Editor, track: TrackId, clip: ClipId) -> Option<Clip> {
    let track = editor.timeline().track(track)?;
    track
        .clips()
        .values()
        .find(|placed| placed.id == clip)
        .cloned()
}

#[test]
fn set_enabled_undoes_to_the_state_before_and_the_same_state_is_not_kept() -> TestResult {
    let mut editor = editor()?;
    let (track, clip) = placed(&mut editor, 0, 2)?;
    let before = shape(editor.timeline());
    let rank = editor.history_position();
    editor.set_enabled(clip.id, false)?;
    let after = shape(editor.timeline());
    assert_eq!(
        read(&editor, track, clip.id).map(|placed| placed.enabled),
        Some(false)
    );
    editor.set_enabled(clip.id, false)?;
    assert_eq!(
        editor.history_position(),
        rank + 1,
        "déjà désactivé : rien d'écrit, rien de gardé"
    );
    assert_eq!(editor.undo()?, EditKind::SetEnabled);
    assert_eq!(shape(editor.timeline()), before, "actif à nouveau");
    assert_eq!(editor.redo()?, EditKind::SetEnabled);
    assert_eq!(shape(editor.timeline()), after);
    Ok(())
}

#[test]
fn set_speed_undoes_to_the_speed_before_and_redoes_the_one_after() -> TestResult {
    let mut editor = editor()?;
    let (track, clip) = placed(&mut editor, 0, 2)?;
    let before = shape(editor.timeline());
    let rank = editor.history_position();
    editor.set_speed(clip.id, Ratio::new(2, 1)?)?;
    let after = shape(editor.timeline());
    let end = |editor: &Editor| -> Result<Option<Timecode>, Error> {
        read(editor, track, clip.id)
            .map(|placed| placed.timeline_range().map(|range| range.end()))
            .transpose()
    };
    assert_eq!(
        end(&editor)?,
        Some(seconds(1)?),
        "deux secondes à vitesse double"
    );
    editor.set_speed(clip.id, Ratio::new(4, 2)?)?;
    assert_eq!(
        editor.history_position(),
        rank + 1,
        "la même vitesse, autrement écrite : rien de gardé"
    );
    assert_eq!(editor.undo()?, EditKind::SetSpeed);
    assert_eq!(shape(editor.timeline()), before);
    assert_eq!(end(&editor)?, Some(seconds(2)?));
    assert_eq!(editor.redo()?, EditKind::SetSpeed);
    assert_eq!(shape(editor.timeline()), after);
    Ok(())
}

#[test]
fn a_zero_speed_is_refused_at_the_write_and_leaves_timeline_and_history_as_they_were() -> TestResult
{
    let mut editor = editor()?;
    let (_, clip) = placed(&mut editor, 0, 2)?;
    let before = shape(editor.timeline());
    let rank = editor.history_position();
    let refused = editor.set_speed(clip.id, Ratio::new(0, 1)?);
    assert_eq!(refused, Err(Error::ZeroSpeed));
    assert_eq!(
        refused.map_err(|error| error.to_string()),
        Err("vitesse nulle".to_owned())
    );
    assert_eq!(
        shape(editor.timeline()),
        before,
        "la timeline n'a pas bougé"
    );
    assert_eq!(editor.history_position(), rank, "rien n'est gardé");
    assert_eq!(
        editor.undo()?,
        EditKind::AddClip,
        "la dernière opération reste la pose du clip"
    );
    Ok(())
}

#[test]
fn a_speed_that_leaves_a_faded_cut_undoes_with_the_fade_back_on_it() -> TestResult {
    let mut editor = editor()?;
    let (track, first) = placed(&mut editor, 0, 2)?;
    let second = seconds_at(&mut editor, 2, 2)?;
    editor.add_clip(track, second)?;
    editor.set_transition(track, seconds(2)?, fade(1, 2)?)?;
    let before = shape(editor.timeline());
    editor.set_speed(first.id, Ratio::new(2, 1)?)?;
    let after = shape(editor.timeline());
    let cut = seconds(2)?;
    let fade_at_two = |editor: &Editor| {
        editor
            .timeline()
            .track(track)
            .and_then(|placed| placed.transition_at(cut).cloned())
    };
    assert_eq!(fade_at_two(&editor), None, "la coupe en 2 s n'est plus");
    editor.undo()?;
    assert_eq!(fade_at_two(&editor), Some(fade(1, 2)?), "le fondu revient");
    assert_eq!(shape(editor.timeline()), before);
    editor.redo()?;
    assert_eq!(shape(editor.timeline()), after);
    editor.undo()?;
    assert_eq!(
        shape(editor.timeline()),
        before,
        "le refait a rendu de quoi remettre le fondu une seconde fois"
    );
    Ok(())
}

#[test]
fn set_sound_undoes_each_setting_to_the_one_before_and_keeps_none_twice() -> TestResult {
    let mut editor = editor()?;
    let (track, clip) = placed(&mut editor, 0, 2)?;
    let rank = editor.history_position();
    let half = Volume::new(50).map_err(|_| Error::ZeroDenominator)?;
    editor.set_sound(clip.id, ClipSound::Volume(half))?;
    editor.set_sound(clip.id, ClipSound::FadeIn(seconds(1)?))?;
    editor.set_sound(clip.id, ClipSound::FadeOut(Timecode::new(1, 2)?))?;
    editor.set_sound(clip.id, ClipSound::FadeOut(Timecode::new(2, 4)?))?;
    assert_eq!(editor.history_position(), rank + 3, "le même fondu : rien");
    let sound = |editor: &Editor| {
        read(editor, track, clip.id).map(|placed| (placed.volume, placed.fade_in, placed.fade_out))
    };
    let after = sound(&editor);
    assert_eq!(after, Some((half, seconds(1)?, Timecode::new(1, 2)?)));
    for _ in 0..3 {
        assert_eq!(editor.undo()?, EditKind::SetSound);
    }
    assert_eq!(
        sound(&editor),
        Some((Volume::UNITY, Timecode::ZERO, Timecode::ZERO))
    );
    for _ in 0..3 {
        editor.redo()?;
    }
    assert_eq!(sound(&editor), after);
    Ok(())
}

#[test]
fn fades_longer_than_the_clip_are_refused_and_nothing_is_kept() -> TestResult {
    let mut editor = editor()?;
    let (_, clip) = placed(&mut editor, 0, 2)?;
    editor.set_sound(clip.id, ClipSound::FadeIn(seconds(1)?))?;
    let before = shape(editor.timeline());
    let rank = editor.history_position();
    let refused = editor.set_sound(clip.id, ClipSound::FadeOut(Timecode::new(3, 2)?));
    assert_eq!(
        refused,
        Err(Error::FadesTooLong {
            clip: clip.id,
            max: seconds(2)?
        })
    );
    assert_eq!(shape(editor.timeline()), before);
    assert_eq!(editor.history_position(), rank);
    Ok(())
}

#[test]
fn a_speed_under_which_the_fades_no_longer_fit_is_refused() -> TestResult {
    let mut editor = editor()?;
    let (_, clip) = placed(&mut editor, 0, 2)?;
    editor.set_sound(clip.id, ClipSound::FadeIn(Timecode::new(3, 2)?))?;
    let refused = editor.set_speed(clip.id, Ratio::new(2, 1)?);
    assert!(matches!(refused, Err(Error::FadesTooLong { .. })));
    editor.set_speed(clip.id, Ratio::new(1, 2)?)?;
    Ok(())
}
