use crate::anchor::Anchor;
use crate::editor::tests::{editor, layer, seconds, shape};
use crate::error::GridError;
use crate::frame_rate::FrameRate;
use crate::range::TimeRange;
use crate::ratio::Ratio;
use crate::timecode::Timecode;
use crate::track::TrackKind;

use super::*;

type TestResult = Result<(), Error>;

/// Une piste de titres et deux calques posés, en `[1, 3)` et `[4, 5)`.
fn titled(editor: &mut Editor) -> Result<(TrackId, TextLayer, TextLayer), Error> {
    let text = editor.add_track(TrackKind::Text, "T")?;
    let first = layer(editor, seconds(1)?, seconds(2)?)?;
    let second = layer(editor, seconds(4)?, seconds(1)?)?;
    editor.add_layer(text, first.clone())?;
    editor.add_layer(text, second.clone())?;
    Ok((text, first, second))
}

/// Le calque `id` tel que la timeline le porte.
fn found(editor: &Editor, id: LayerId) -> Option<TextLayer> {
    editor.timeline().layer(id).map(|(_, layer)| layer.clone())
}

/// Les identifiants des calques de la première piste, par début.
fn order(editor: &Editor) -> Vec<LayerId> {
    editor.timeline().tracks()[0]
        .layers()
        .map(|layer| layer.id)
        .collect()
}

#[test]
fn add_layer_undoes_by_putting_the_track_back_and_redoes_the_same_layer() -> TestResult {
    let mut editor = editor()?;
    let text = editor.add_track(TrackKind::Text, "T")?;
    let bare = shape(editor.timeline());
    let layer = layer(&mut editor, seconds(1)?, seconds(2)?)?;
    editor.add_layer(text, layer.clone())?;
    let titled = shape(editor.timeline());
    editor.undo()?;
    assert_eq!(shape(editor.timeline()), bare);
    editor.redo()?;
    assert_eq!(shape(editor.timeline()), titled);
    let layers: Vec<&TextLayer> = editor.timeline().tracks()[0].layers().collect();
    assert_eq!(layers, [&layer]);
    let unknown: TrackId = editor.fresh()?;
    assert_eq!(
        editor.add_layer(unknown, layer),
        Err(Error::UnknownTrack { track: unknown })
    );
    Ok(())
}

#[test]
fn update_layer_undoes_to_the_layer_before_and_redoes_the_one_after() -> TestResult {
    let mut editor = editor()?;
    let (_, first, second) = titled(&mut editor)?;
    let before = shape(editor.timeline());
    let mut revised = first.clone();
    revised.range = TimeRange::new(seconds(6)?, seconds(2)?)?;
    revised.set_content("Titre revu")?;
    revised.style.size_px = 64;
    revised.anchor = Anchor::BottomCenter;
    revised.set_position(Ratio::HALF, Ratio::new(9, 10)?)?;
    editor.update_layer(revised.clone())?;
    let after = shape(editor.timeline());
    assert_eq!(
        order(&editor),
        [second.id, first.id],
        "réindexé après l'autre"
    );
    assert_eq!(editor.undo()?, EditKind::UpdateLayer);
    assert_eq!(shape(editor.timeline()), before);
    assert_eq!(found(&editor, first.id), Some(first));
    assert_eq!(editor.redo()?, EditKind::UpdateLayer);
    assert_eq!(shape(editor.timeline()), after);
    assert_eq!(found(&editor, revised.id), Some(revised));
    Ok(())
}

#[test]
fn remove_layer_undoes_by_putting_it_back_and_redoes_the_removal() -> TestResult {
    let mut editor = editor()?;
    let (_, first, second) = titled(&mut editor)?;
    let titled = shape(editor.timeline());
    assert_eq!(editor.remove_layer(first.id), Some(first.clone()));
    assert_eq!(order(&editor), [second.id]);
    let removed = shape(editor.timeline());
    assert_eq!(editor.undo()?, EditKind::RemoveLayer);
    assert_eq!(shape(editor.timeline()), titled);
    assert_eq!(order(&editor), [first.id, second.id]);
    assert_eq!(editor.redo()?, EditKind::RemoveLayer);
    assert_eq!(shape(editor.timeline()), removed);
    Ok(())
}

/// Un refus, un calque remplacé par lui-même et un retrait d'inconnu
/// n'écrivent ni la timeline ni l'historique : les deux rangs restent, et
/// ce qui pouvait se refaire le peut encore.
#[test]
fn a_refused_or_empty_layer_write_leaves_the_history_as_it_was() -> TestResult {
    let mut editor = editor()?;
    let (text, first, second) = titled(&mut editor)?;
    let third = layer(&mut editor, seconds(8)?, seconds(1)?)?;
    editor.add_layer(text, third)?;
    editor.undo()?;
    let state = shape(editor.timeline());
    let unknown: LayerId = editor.fresh()?;
    let mut stranger = first.clone();
    stranger.id = unknown;
    assert_eq!(
        editor.update_layer(stranger),
        Err(LayerError::UnknownLayer { layer: unknown }.into())
    );
    let mut onto = first.clone();
    onto.range = TimeRange::new(seconds(4)?, seconds(1)?)?;
    assert_eq!(
        editor.update_layer(onto),
        Err(LayerError::LayerOverlap {
            track: text,
            a: second.id,
            b: first.id,
        }
        .into())
    );
    assert_eq!(editor.update_layer(first), Ok(()), "lui-même");
    assert_eq!(editor.remove_layer(unknown), None);
    assert_eq!(shape(editor.timeline()), state, "rien d'écrit");
    // Trois pas faits — la piste, deux calques — et la pose du troisième
    // à refaire.
    assert_eq!(
        (editor.history_position(), editor.redo_position()),
        (3, 1),
        "rien de gardé"
    );
    assert_eq!(
        editor.redo()?,
        EditKind::AddLayer,
        "la pose défaite se refait"
    );
    Ok(())
}

/// La trame d'une plage déplacée se juge sous l'éditeur comme à la pose :
/// un `update` ne la contourne pas, et son refus ne garde rien.
#[test]
fn update_layer_refuses_a_range_moved_off_the_frame_and_keeps_no_step() -> TestResult {
    let mut editor = editor()?;
    let (_, first, _) = titled(&mut editor)?;
    let state = shape(editor.timeline());
    let mut moved = first.clone();
    moved.range = TimeRange::new(Timecode::new(1, 3)?, seconds(2)?)?;
    assert_eq!(
        editor.update_layer(moved),
        Err(GridError::OffFrame {
            at: Timecode::new(1, 3)?,
            frame: Timecode::new(8, 25)?,
            rate: FrameRate::FPS_25,
        }
        .into())
    );
    assert_eq!(shape(editor.timeline()), state, "rien d'écrit");
    assert_eq!(
        (editor.history_position(), editor.redo_position()),
        (3, 0),
        "rien de gardé"
    );
    Ok(())
}
