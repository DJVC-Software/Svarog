//! Chaque replacement, appliqué puis défait, rend la forme d'avant, et
//! refait, celle d'après ; un écart nul ou un déplacement sur place ne
//! laisse rien à défaire.

use crate::clip::Clip;
use crate::editor::tests::{editor, fade, media, placed, seconds, seconds_at, shape};
use crate::ids::TrackId;
use crate::media_ref::MediaRef;
use crate::range::TimeRange;
use crate::track::TrackKind;

use super::*;

type TestResult = Result<(), Error>;

/// Trois clips bout à bout d'un même média de dix secondes — `[0, 2)`,
/// `[2, 4)`, `[4, 6)`, sources `[1, 3)`, `[3, 5)`, `[5, 7)` —, un fondu
/// sur chaque coupe, et le second lié à un clip audio `[2, 4)` d'un autre
/// média.
struct Row {
    video: TrackId,
    middle: Clip,
    media: MediaRef,
    catalog: MediaCatalog,
}

fn row(editor: &mut Editor) -> Result<Row, Error> {
    let video = editor.add_track(TrackKind::Video, "V")?;
    let media = media(editor.fresh()?, 10)?;
    let mut clips = Vec::new();
    for at in [0, 2, 4] {
        let mut clip = seconds_at(editor, at, 2)?;
        clip.media = media.id;
        clip.source = TimeRange::new(seconds(at + 1)?, seconds(2)?)?;
        editor.add_clip(video, clip.clone())?;
        clips.push(clip);
    }
    for at in [2, 4] {
        editor.set_transition(video, seconds(at)?, fade(1, 2)?)?;
    }
    let (_, sound) = placed(editor, 2, 2)?;
    editor.link(&[clips[1].id, sound.id])?;
    let catalog = [media, self::media(sound.media, 8)?].into_iter().collect();
    Ok(Row {
        video,
        middle: clips[1].clone(),
        media,
        catalog,
    })
}

#[test]
fn move_clip_undoes_the_members_and_the_transitions_left_behind() -> TestResult {
    let mut editor = editor()?;
    let Row {
        video,
        middle,
        catalog,
        ..
    } = row(&mut editor)?;
    let before = shape(editor.timeline());
    let to = Move {
        track: video,
        at: seconds(9)?,
    };
    editor.move_clip(middle.id, to, &catalog)?;
    let after = shape(editor.timeline());
    assert_ne!(after, before);
    editor.undo()?;
    assert_eq!(shape(editor.timeline()), before);
    editor.redo()?;
    assert_eq!(shape(editor.timeline()), after);
    editor.undo()?;
    let same = Move {
        track: video,
        at: middle.position,
    };
    editor.move_clip(middle.id, same, &catalog)?;
    assert_eq!(shape(editor.timeline()), before, "sur place");
    editor.redo()?;
    assert_eq!(
        shape(editor.timeline()),
        after,
        "un déplacement sur place n'écrit rien et ne ferme pas ce qui pouvait se refaire"
    );
    Ok(())
}

#[test]
fn slip_undoes_by_slipping_back_the_clip_and_its_members() -> TestResult {
    let mut editor = editor()?;
    let Row {
        middle, catalog, ..
    } = row(&mut editor)?;
    let before = shape(editor.timeline());
    editor.slip(middle.id, seconds(1)?, &catalog)?;
    let after = shape(editor.timeline());
    assert_ne!(after, before);
    editor.undo()?;
    assert_eq!(shape(editor.timeline()), before);
    editor.redo()?;
    assert_eq!(shape(editor.timeline()), after);
    editor.undo()?;
    editor.slip(middle.id, seconds(0)?, &catalog)?;
    assert_eq!(
        editor.redo(),
        Ok(EditKind::Slip),
        "un écart nul ne ferme rien"
    );
    editor.undo()?;
    assert_eq!(
        editor.slip(middle.id, seconds(-4)?, &catalog),
        Err(Error::SourceExhausted {
            clip: middle.id,
            media: middle.media
        })
    );
    assert_eq!(shape(editor.timeline()), before);
    Ok(())
}

#[test]
fn slide_undoes_by_sliding_back_between_the_same_neighbours() -> TestResult {
    let mut editor = editor()?;
    let Row {
        middle,
        media,
        catalog,
        ..
    } = row(&mut editor)?;
    let before = shape(editor.timeline());
    let one: MediaCatalog = [media].into_iter().collect();
    editor.slide(middle.id, seconds(1)?, &one)?;
    let after = shape(editor.timeline());
    assert_ne!(after, before);
    editor.undo()?;
    assert_eq!(shape(editor.timeline()), before);
    editor.redo()?;
    assert_eq!(shape(editor.timeline()), after);
    editor.undo()?;
    editor.slide(middle.id, seconds(0)?, &catalog)?;
    editor.redo()?;
    assert_eq!(
        shape(editor.timeline()),
        after,
        "un écart nul n'écrit rien et ne ferme pas ce qui pouvait se refaire"
    );
    assert!(
        editor.slide(middle.id, seconds(9)?, &catalog).is_err(),
        "le suivant n'aurait plus rien"
    );
    assert_eq!(shape(editor.timeline()), after, "rien d'écrit sur refus");
    Ok(())
}
