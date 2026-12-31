//! Retirer et ajouter : `ripple_delete`, `lift`, `extract`, `add_track`,
//! `remove_track`.

use svarog_timeline::{ClipId, Editor, Error, TimeRange, TrackKind};

use crate::tools::tracks::TrackRef;

use super::report::Created;

/// Retire `clip` de `track` et avance ce qui le suivait.
///
/// # Errors
///
/// Ce que le domaine refuse : piste inconnue, clip inconnu ou d'une autre
/// piste.
pub(super) fn ripple_delete(
    editor: &mut Editor,
    track: &TrackRef,
    clip: ClipId,
) -> Result<Created, Error> {
    let track = track.resolve(editor.timeline())?;
    editor.ripple_delete(track, clip)?;
    Ok(Created::nothing())
}

/// Vide `range` de `track` en laissant le trou.
///
/// # Errors
///
/// Ce que le domaine refuse du vidage : piste inconnue, ou ce qu'il refuse
/// de couper.
pub(super) fn lift(
    editor: &mut Editor,
    track: &TrackRef,
    range: TimeRange,
) -> Result<Created, Error> {
    let track = track.resolve(editor.timeline())?;
    editor.lift(track, range)?;
    Ok(Created::nothing())
}

/// Vide `range` de toutes les pistes et referme le trou.
///
/// # Errors
///
/// Ce que le domaine refuse du vidage.
pub(super) fn extract(editor: &mut Editor, range: TimeRange) -> Result<Created, Error> {
    editor.extract(range)?;
    Ok(Created::nothing())
}

/// Ajoute une piste `kind` nommée `name` à la fin de la pile.
///
/// # Errors
///
/// Ce que le domaine refuse : un nom déjà porté, ou la pile pleine.
pub(super) fn add_track(
    editor: &mut Editor,
    kind: TrackKind,
    name: String,
) -> Result<Created, Error> {
    Ok(Created::track(editor.add_track(kind, name)?))
}

/// Retire la piste `track` et tout ce qu'elle porte.
///
/// # Errors
///
/// [`Error::UnknownTrack`] si aucune piste ne porte cet identifiant. Le
/// domaine, lui, ne refuse rien : il rend la piste retirée, ou `None`, et
/// ne garde rien à défaire. C'est la frontière qui en fait un refus, parce
/// que l'agent qui nomme une piste absente a un modèle faux de l'état, et
/// qu'une réponse de succès le lui cacherait — `timeline_inspect` refuse
/// déjà la même piste du même code.
pub(super) fn remove_track(editor: &mut Editor, track: &TrackRef) -> Result<Created, Error> {
    let track = track.resolve(editor.timeline())?;
    editor
        .remove_track(track)
        .map(|_| Created::nothing())
        .ok_or(Error::UnknownTrack { track })
}
