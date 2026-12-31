//! Les gestes : `split_all`, `ripple_delete_clips`, `lift_clips` (SV-274).
//!
//! Chacun appelle une méthode de l'éditeur qui joue ses opérations en une
//! commande : un pas d'historique sous l'étiquette du geste, et rien d'écrit
//! sur le refus de l'une, après que d'autres ont écrit. Le tout-ou-rien est
//! au domaine, pas ici : `ProjectService::command` ne reprend rien d'une
//! commande refusée.

use svarog_timeline::{Editor, Error, Timecode, Track, TrackId};

use super::params::Gesture;
use super::report::Created;

/// Joue `gesture` sur `editor` et rend ce qu'il a créé.
///
/// # Errors
///
/// Ce que le domaine refuse du geste ; rien n'est alors écrit.
pub(super) fn apply(editor: &mut Editor, gesture: Gesture) -> Result<Created, Error> {
    match gesture {
        Gesture::SplitAll(tracks, at) => split_all(editor, tracks, at),
        Gesture::RippleDeleteClips(clips) => {
            editor.ripple_delete_clips(&clips)?;
            Ok(Created::nothing())
        }
        Gesture::LiftClips(clips) => {
            editor.lift_clips(&clips)?;
            Ok(Created::nothing())
        }
    }
}

/// Coupe en `at` les pistes `tracks`, ou toutes les pistes non verrouillées
/// dans l'ordre d'empilement, et rend les moitiés de chaque clip coupé,
/// gauche puis droite, piste par piste.
///
/// Sans liste, les verrouillées sont sautées, comme `extract` et le ripple
/// de toutes les pistes les sautent : le domaine refuse une piste
/// verrouillée qu'on lui nomme, et « toutes » ne la nomme pas.
///
/// # Errors
///
/// Ce que le domaine refuse d'une coupe ; rien n'est alors écrit.
fn split_all(
    editor: &mut Editor,
    tracks: Option<Vec<TrackId>>,
    at: Timecode,
) -> Result<Created, Error> {
    let tracks = match tracks {
        Some(tracks) => tracks,
        None => editor
            .timeline()
            .tracks()
            .iter()
            .filter(|track| !track.locked)
            .map(Track::id)
            .collect(),
    };
    let halves = editor.split_all(&tracks, at)?;
    let clips = halves
        .into_iter()
        .flat_map(|(left, right)| [left, right])
        .collect();
    Ok(Created {
        clips,
        ..Created::nothing()
    })
}
