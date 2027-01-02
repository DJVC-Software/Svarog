//! La garde d'un écart calculé sur un état périmé (SV-273).
//!
//! `trim`, `slip` et `slide` déplacent d'un écart que le client calcule
//! d'après sa lecture ; `seen` dit ce qu'il a lu du clip et des autres
//! membres de son groupe de liens. La garde le compare au clip et à son
//! groupe tels qu'ils sont, et refuse par `stale_clip` si l'un a changé.
//!
//! **Sous le verrou de l'écriture.** `timeline_edit` l'appelle sans rendre
//! la garde du `Mutex` du projet entre elle et la commande : rendue entre
//! les deux, une écriture d'une autre session y passerait, et deux
//! sessions qui ont lu le même clip écriraient toutes deux leur écart.
//!
//! **Le groupe entier.** `trim` et `slip` déplacent chaque membre du même
//! écart : un lien posé ou défait depuis la lecture, ou un membre changé
//! seul, ferait écrire l'écart sur un membre que le client n'a pas vu tel
//! qu'il est. `slide`, qui ne se propage pas, est gardé de même : une
//! grammaire de `seen` pour les trois. Ni la piste du clip ni les voisins
//! que `slide` rogne ne sont comparés : `seen` ne les décrit pas.

use serde_json::{Value, json};
use svarog_timeline::{Clip, ClipId, LinkGroup, MediaId, Timeline, TrackId};

use crate::error::adapter::STALE_CLIP;
use crate::error::{ToolError, text, tool_error};
use crate::tools::timeline::items;

use super::params::{Edit, Op, Seen, Times};
use super::{added, batch, passage};
use crate::error::ToolFailure;
use crate::server::SvarogServer;
use svarog_project::ProjectService;

impl SvarogServer {
    /// `edit` jugé contre la timeline de `service`, ou contre le contenu
    /// de `block` qu'il écrit (SV-526) : les effets et les transitions
    /// d'extension contre leur manifeste (`added.rs`, `passage.rs`), puis la garde de `seen` (`stale.rs`).
    pub(super) fn judged(
        &self,
        service: &ProjectService,
        edit: &Edit,
        block: Option<MediaId>,
    ) -> Result<(), ToolFailure> {
        let inside;
        let timeline = match block {
            Some(block) => {
                inside = service.block_timeline(block).map_err(ToolError::from)?;
                &inside
            }
            None => service.editor().map_err(ToolError::from)?.timeline(),
        };
        added::checked(edit, timeline, self.effects())?;
        passage::checked(edit, timeline, self.effects())?;
        match edit {
            Edit::One(op) => check(timeline, op)?,
            Edit::Batch(ops) => batch::check(timeline, ops)?,
        }
        Ok(())
    }
}

/// Rien si `op` ne dit pas ce que l'appelant a lu, ou si le clip qu'il
/// nomme et son groupe sont tels qu'il les a lus.
///
/// # Errors
///
/// `stale_clip` si le clip ou son groupe a changé, avec en `details.found`
/// l'entrée du clip telle que `timeline_inspect` la rendrait, et en
/// `details.links` celles des autres membres.
pub(super) fn check(timeline: &Timeline, op: &Op) -> Result<(), ToolError> {
    let Some((clip, seen)) = seen(op) else {
        return Ok(());
    };
    // Un clip retiré depuis la lecture n'est pas un clip changé : le
    // domaine le refuse en `unknown_clip`, et c'est ce refus qui dit à
    // l'appelant qu'il n'y a plus d'écart à calculer.
    let Some((track, found)) = timeline.clip(clip) else {
        return Ok(());
    };
    let group = timeline.link_of(clip);
    let links = members(timeline, clip, group);
    let mut now = Vec::with_capacity(links.len());
    for (member, _, placed) in &links {
        now.push((*member, times(placed)?));
    }
    if times(found)? == seen.clip && now == seen.links {
        return Ok(());
    }
    let group = group.map(LinkGroup::id);
    let entries = links
        .iter()
        .map(|(_, track, placed)| items::clip(*track, placed, group))
        .collect::<Result<Vec<Value>, ToolError>>()?;
    let found = items::clip(track, found, group)?;
    let details = json!({ "clip": text(clip), "found": found, "links": entries });
    Err(tool_error(
        STALE_CLIP,
        format!("clip {clip:?} ou son groupe changé depuis sa lecture"),
    )
    .with_details(details))
}

/// Le clip que nomme une opération à écart relatif, et ce que l'appelant
/// en a lu, s'il l'a dit.
// Aucun joker : une opération neuve doit dire ici si elle porte un écart.
fn seen(op: &Op) -> Option<(ClipId, &Seen)> {
    match op {
        Op::Trim(clip, _, seen) | Op::Slip(clip, _, seen) | Op::Slide(clip, _, seen) => {
            seen.as_ref().map(|seen| (*clip, seen))
        }
        Op::Insert(..)
        | Op::Overwrite(..)
        | Op::Split(..)
        | Op::Move(..)
        | Op::RippleDelete(..)
        | Op::Lift(..)
        | Op::Extract(..)
        | Op::AddTrack(..)
        | Op::RemoveTrack(..)
        | Op::SetTransition(..)
        | Op::RemoveTransition(..)
        | Op::SetTrack(..)
        | Op::SetClip(..)
        | Op::Link(..)
        | Op::Unlink(..)
        | Op::SetMarker(..)
        | Op::RemoveMarker(..)
        | Op::Gesture(..)
        | Op::Snapped(..) => None,
    }
}

/// Les autres membres du groupe `group` de `clip`, par identifiant
/// croissant, chacun avec sa piste ; aucun s'il n'est pas lié.
fn members<'t>(
    timeline: &'t Timeline,
    clip: ClipId,
    group: Option<&LinkGroup>,
) -> Vec<(ClipId, TrackId, &'t Clip)> {
    group
        .into_iter()
        .flat_map(LinkGroup::members)
        .filter(|&&member| member != clip)
        // Chaque membre d'un groupe est posé (invariant du domaine) : le
        // filtre ne perd rien.
        .filter_map(|&member| {
            let (track, placed) = timeline.clip(member)?;
            Some((member, track, placed))
        })
        .collect()
}

/// Le clip tel qu'il est, dans la forme de `seen` : les quatre valeurs que
/// `timeline_inspect` en écrit.
///
/// # Errors
///
/// `zero_speed` ou `overflow` si le clip n'a pas d'intervalle sur sa piste :
/// aucun clip posé n'est dans ce cas (`items::clip`).
fn times(clip: &Clip) -> Result<Times, ToolError> {
    Ok(Times {
        position: clip.position,
        duration: clip.timeline_range()?.duration(),
        source_start: clip.source.start(),
        source_duration: clip.source.duration(),
    })
}
