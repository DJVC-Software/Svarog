//! Ce qu'imbriquer et désimbriquer demandent au montage des étiquettes :
//! un bloc déjà posé, et de quoi en poser un autre.

use crate::editor::Editor;
use crate::editor::tests::seconds_at;
use crate::error::Error;
use crate::frame_rate::FrameRate;
use crate::ids::{ClipId, MediaId};
use crate::nest::Nest;
use crate::track::TrackKind;

/// Un bloc d'un clip de deux secondes, posé à 10 s sur une piste vidéo à
/// lui, et son contenu.
pub(super) fn block(editor: &mut Editor) -> Result<(ClipId, Nest), Error> {
    let track = editor.add_track(TrackKind::Video, "V2")?;
    let clip = seconds_at(editor, 10, 2)?;
    let id = clip.id;
    editor.add_clip(track, clip)?;
    nest(editor, id)
}

/// Le clip `clip` imbriqué seul, et le contenu du bloc.
pub(super) fn nest(editor: &mut Editor, clip: ClipId) -> Result<(ClipId, Nest), Error> {
    let plan = editor.timeline().nest_plan(&[clip])?;
    let media: MediaId = editor.fresh()?;
    let reference = plan.nest().media_ref(media, FrameRate::FPS_25);
    let block = editor.nest(&plan, &reference)?;
    Ok((block, plan.nest().clone()))
}
