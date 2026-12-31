//! La façon de jouer un geste groupé tiré au sort (SV-274) : couper
//! plusieurs pistes à un instant, retirer une sélection de clips. Deux
//! tirages d'une sélection peuvent désigner le même clip : le geste refuse
//! alors au second retrait, après que le premier a écrit, et la propriété
//! exige qu'il n'ait rien écrit.

use crate::editor::Editor;
use crate::editor::property::draw::{Draw, Pick};
use crate::editor::property::play::{Played, picked, ticks};
use crate::error::Error;
use crate::ids::{ClipId, TrackId};

/// Les pistes dont le rang, modulo quatre, est dans `mask`, dans l'ordre
/// d'empilement ; toutes si `mask` est nul.
fn tracks(editor: &Editor, mask: u8) -> Vec<TrackId> {
    let kept = |rank: usize| mask == 0 || mask & (1 << (rank % 4)) != 0;
    let tracks = editor.timeline().tracks().iter().enumerate();
    tracks
        .filter(|&(rank, _)| kept(rank))
        .map(|(_, track)| track.id())
        .collect()
}

/// Les clips que les `count` premiers tirages désignent, dans l'ordre.
fn selection(editor: &Editor, picks: [Pick; 3], count: usize) -> Vec<ClipId> {
    picks
        .into_iter()
        .take(count)
        .filter_map(|pick| picked(editor, pick))
        .map(|clip| clip.id)
        .collect()
}

/// Joue un geste groupé ; les autres tirages ont été joués avant.
pub(super) fn play_gesture(editor: &mut Editor, draw: Draw) -> Result<Played, Error> {
    Ok(match draw {
        Draw::SplitAll(mask, at) => {
            let tracks = tracks(editor, mask);
            editor.split_all(&tracks, ticks(at)?).map(drop)
        }
        Draw::RippleDeleteClips(picks, count) => {
            let clips = selection(editor, picks, count);
            editor.ripple_delete_clips(&clips)
        }
        Draw::LiftClips(picks, count) => {
            let clips = selection(editor, picks, count);
            editor.lift_clips(&clips)
        }
        // Les autres gestes sont ceux des fonctions d'avant, qui ne passent
        // que ceux-ci.
        _ => Ok(()),
    })
}
