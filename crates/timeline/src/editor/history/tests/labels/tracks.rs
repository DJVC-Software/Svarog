//! Les réglages de piste que l'épreuve des étiquettes joue sous une seule
//! branche (`labels.rs`) : muette, en solo, à
//! gauche.

use crate::duck::Duck;
use crate::editor::Editor;
use crate::editor::kind::EditKind;
use crate::error::Error;
use crate::ids::TrackId;
use crate::level::Level;
use crate::pan::Pan;

/// Pose sur la piste `video` le réglage que `kind` nomme : muette, en
/// solo, sous une autre ou à gauche.
pub(super) fn mix(editor: &mut Editor, kind: EditKind, video: TrackId) -> Result<(), Error> {
    match kind {
        EditKind::SetMuted => editor.set_muted(video, true)?,
        EditKind::SetSolo => editor.set_solo(video, true)?,
        EditKind::SetDuck => editor.set_duck(video, Some(duck(editor, video)?))?,
        EditKind::SetSynthetic => editor.set_synthetic(video, true)?,
        _ => editor.set_track_pan(video, Pan::new(-50).unwrap_or_default())?,
    }
    Ok(())
}

/// Un ducking de 12 dB sous la première piste qui n'est pas `video`.
fn duck(editor: &Editor, video: TrackId) -> Result<Duck, Error> {
    let tracks = editor.timeline().tracks();
    let other = tracks.iter().find(|track| track.id() != video);
    let under = other.ok_or(Error::UnknownTrack { track: video })?.id();
    let depth = Level::new(12).unwrap_or_else(|_| unreachable!());
    Ok(Duck { under, depth })
}
