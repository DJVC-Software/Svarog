//! Déplacer : `move`, `slip`, `slide`.
//!
//! Les trois bornent la source d'un clip, ou celle de ses voisins : elles
//! reçoivent donc le catalogue des médias, que la timeline ne garde pas.

use svarog_timeline::{ClipId, Editor, Error, MediaCatalog, Move, Timecode};

use crate::tools::tracks::TrackRef;

use super::report::Created;

/// Déplace `clip` sur la piste et à l'instant de `to`, la sienne ou une
/// autre.
///
/// # Errors
///
/// Ce que le domaine refuse du nom de la piste ; ce qu'il refuse du
/// déplacement : clip inconnu, piste inconnue, place occupée, média
/// inconnu.
pub(super) fn move_clip(
    editor: &mut Editor,
    catalog: &MediaCatalog,
    clip: ClipId,
    (track, at): (&TrackRef, Timecode),
) -> Result<Created, Error> {
    let to = Move {
        track: track.resolve(editor.timeline())?,
        at,
    };
    editor.move_clip(clip, to, catalog)?;
    Ok(Created::nothing())
}

/// Fait glisser de `delta` la part de média que `clip` joue, sans le
/// déplacer.
///
/// # Errors
///
/// Ce que le domaine refuse du glissement : clip inconnu, média inconnu,
/// source épuisée d'un côté ou de l'autre.
pub(super) fn slip(
    editor: &mut Editor,
    catalog: &MediaCatalog,
    clip: ClipId,
    delta: Timecode,
) -> Result<Created, Error> {
    editor.slip(clip, delta, catalog)?;
    Ok(Created::nothing())
}

/// Déplace `clip` de `delta` sur sa piste et rogne ses voisins d'autant.
///
/// # Errors
///
/// Ce que le domaine refuse du glissement : clip inconnu, voisin trop
/// court, source épuisée.
pub(super) fn slide(
    editor: &mut Editor,
    catalog: &MediaCatalog,
    clip: ClipId,
    delta: Timecode,
) -> Result<Created, Error> {
    editor.slide(clip, delta, catalog)?;
    Ok(Created::nothing())
}
