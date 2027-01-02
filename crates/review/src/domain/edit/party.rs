//! Ce qu'un appui prend dans la scène : un clip et les membres de son
//! groupe de liens, ou une coupe et ses deux clips.
//!
//! **Le verrou se lit à l'appui.** Le serveur refuse toute écriture sur
//! une piste verrouillée (`track_locked`), et propage un déplacement, un
//! rognage ou une coupe à chaque membre du groupe, y compris sur une autre
//! piste : un refus sur un membre n'écrit rien nulle part. Un geste qui
//! partirait sur une telle piste aurait menti jusqu'au relâchement. Le
//! serveur publie le verrou (SV-268) : le geste ne part pas.
//!
//! Le clip se cherche dans toute la scène, une fois par appui, et à chaque
//! image où le pointeur survole le bord d'un clip, pour que le curseur ne
//! promette pas un rognage qui ne partira pas (`window/grip.rs`) ; jamais
//! pendant le glissé.

use std::iter;

use svarog_timeline::{Timecode, TransitionKind};

use super::{Placed, Seen, Times};
use crate::domain::scene::{Block, ItemId, Lane, Scene, TrackId};

/// Un clip pris par un appui, et les membres de son groupe de liens, dans
/// l'ordre des pistes puis par début.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(in crate::domain) struct Party {
    /// Le clip pris.
    pub(in crate::domain) piece: Placed,
    /// Les autres clips de son groupe ; aucun hors groupe.
    pub(in crate::domain) members: Vec<Placed>,
    /// Ce que la scène a lu de lui et de ses membres, que son rognage
    /// redit au serveur.
    pub(in crate::domain) seen: Seen,
}

/// Une coupe prise par un appui : l'instant où un clip finit et où un
/// autre commence, sur une piste.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(in crate::domain) struct Cut {
    /// La piste de la coupe.
    pub(in crate::domain) track: TrackId,
    /// L'instant de la coupe.
    pub(in crate::domain) at: Timecode,
    /// Le clip qui y finit.
    pub(in crate::domain) outgoing: Placed,
    /// Le clip qui y commence.
    pub(in crate::domain) incoming: Placed,
    /// La forme de la transition qu'elle porte, celle qu'un geste sur sa
    /// durée garde ; le fondu enchaîné sur une coupe nue.
    pub(in crate::domain) kind: TransitionKind,
}

impl Party {
    /// Le clip `clip` et les membres de son groupe ; `None` si la scène ne
    /// le porte pas, si sa piste ou celle d'un membre est verrouillée, ou
    /// si l'un ne dit pas sa source, ce qu'aucune lecture ne rend d'un clip.
    pub(in crate::domain) fn take(scene: &Scene, clip: &ItemId) -> Option<Self> {
        let (lane, block) = scene.lanes().iter().find_map(|lane| {
            let block = lane.clips.items().iter().find(|block| block.id == *clip)?;
            Some((lane, block))
        })?;
        let group = block.link.iter().flat_map(|group| scene.linked(group));
        let members: Vec<(&Lane, &Block)> = group.filter(|(_, other)| other.id != *clip).collect();
        if lane.locked || members.iter().any(|(lane, _)| lane.locked) {
            return None;
        }
        let links = members
            .iter()
            .map(|(_, member)| Some((member.id.clone(), times(member)?)));
        let seen = Seen {
            clip: times(block)?,
            links: links.collect::<Option<_>>()?,
        };
        Some(Self {
            piece: placed(lane, block),
            members: members
                .into_iter()
                .map(|(lane, block)| placed(lane, block))
                .collect(),
            seen,
        })
    }

    /// Le clip pris, puis ses membres.
    pub(in crate::domain) fn all(&self) -> impl Iterator<Item = &Placed> {
        iter::once(&self.piece).chain(&self.members)
    }

    /// La garde d'une opération sur ce clip : lui et ses membres, tels que
    /// la scène les place.
    pub(in crate::domain) fn guard(&self) -> Vec<Placed> {
        self.all().cloned().collect()
    }
}

impl Cut {
    /// La coupe `at` de la piste `track` ; `None` si la piste est absente
    /// ou verrouillée, ou si aucun clip n'y finit ou aucun n'y commence.
    pub(in crate::domain) fn take(scene: &Scene, track: &TrackId, at: Timecode) -> Option<Self> {
        let lane = lane(scene, track).filter(|lane| !lane.locked)?;
        let clips = lane.clips.items();
        let outgoing = clips.iter().find(|block| block.span.end() == at)?;
        let incoming = clips.iter().find(|block| block.span.start() == at)?;
        let posed = lane.fades.items().iter().find(|fade| fade.at == at);
        Some(Self {
            track: track.clone(),
            at,
            outgoing: placed(lane, outgoing),
            incoming: placed(lane, incoming),
            kind: posed.map_or(TransitionKind::CrossFade, |fade| fade.kind.clone()),
        })
    }
}

/// La piste `track` de la scène.
pub(in crate::domain) fn lane<'s>(scene: &'s Scene, track: &TrackId) -> Option<&'s Lane> {
    scene.lanes().iter().find(|lane| lane.track_id == *track)
}

/// Les quatre valeurs de temps du clip `block`, telles que la scène les a
/// lues ; `None` sans source.
fn times(block: &Block) -> Option<Times> {
    Some(Times {
        span: block.span,
        source: block.source?,
    })
}

/// Le clip `block` de la piste `lane`, tel que la scène le place.
fn placed(lane: &Lane, block: &Block) -> Placed {
    Placed {
        track: lane.track_id.clone(),
        clip: block.id.clone(),
        span: block.span,
    }
}
