//! Ce que la fenêtre fait d'une piste (SV-364) : en ajouter une, la
//! retirer, la taire et la verrouiller, chaque fois par un seul
//! `timeline_edit` que `timeline_undo` défait.
//!
//! **Sans garde.** Chaque opération nomme sa piste par son identifiant, ou
//! n'en nomme aucune : rien n'y est calculé sur la place d'un clip.
//!
//! **Une piste verrouillée ne se retire pas.** Le serveur ne le refuse pas
//! (`Editor::remove_track` ne juge rien) ; mais le verrou dit qu'on ne
//! touche plus à ce qu'elle porte, et la retirer d'un clic l'emporterait
//! entière. Il faut la déverrouiller d'abord. Le reste, le serveur le juge.
//!
//! **Autant de pistes vidéo qu'on veut** (SV-401) : le rendu les pose
//! l'une sur l'autre, la plus récente au-dessus, et le choix d'une piste
//! neuve propose toujours la vidéo (`ADDABLE`). Jusqu'à SV-401 il ne la
//! proposait pas, le rendu refusant toute seconde piste vidéo.
//!
//! **Le nom d'une piste neuve** est celui de sa nature suivi de son rang
//! parmi les pistes de cette nature : « Vidéo 2 » à côté de « Vidéo ». Il
//! dit ce qu'elle est sans demander de nom, que l'agent peut changer.

use svarog_timeline::TrackKind;

use super::{Edit, Op, TrackSetting, lane};

/// Les natures qu'une piste neuve peut prendre, dans l'ordre du choix :
/// celles qui portent un clip ou un titre, la rangée des sous-titres étant
/// à part.
pub const ADDABLE: [TrackKind; 3] = [TrackKind::Video, TrackKind::Audio, TrackKind::Text];
use crate::domain::scene::{Scene, TrackId};

impl Edit {
    /// Une piste de nature `kind` ajoutée après les autres, sous le nom de
    /// sa nature et de son rang parmi celles de `scene` ; `None` si `kind`
    /// n'est pas parmi `ADDABLE`.
    #[must_use]
    pub fn add_track(scene: &Scene, kind: TrackKind) -> Option<Self> {
        if !ADDABLE.contains(&kind) {
            return None;
        }
        let rank = count(scene, kind) + 1;
        let name = format!("{} {rank}", kind_name(kind));
        Some(Self::untargeted(Op::AddTrack { kind, name }))
    }

    /// La piste `track` retirée, avec tout ce qu'elle porte ; `None` si la
    /// scène ne la porte pas, ou si elle est verrouillée.
    #[must_use]
    pub fn remove_track(scene: &Scene, track: &TrackId) -> Option<Self> {
        lane(scene, track).filter(|lane| !lane.locked)?;
        let track = track.clone();
        Some(Self::untargeted(Op::RemoveTrack { track }))
    }

    /// Le réglage `setting` posé sur la piste `track` ; `None` si la scène
    /// ne la porte pas, ou si elle l'a déjà : le serveur n'écrirait rien.
    #[must_use]
    pub fn set_track(scene: &Scene, track: &TrackId, setting: TrackSetting) -> Option<Self> {
        let lane = lane(scene, track)?;
        let already = match setting {
            TrackSetting::Muted(muted) => lane.muted == muted,
            TrackSetting::Locked(locked) => lane.locked == locked,
            TrackSetting::Volume(volume) => lane.volume == volume,
            TrackSetting::Solo(solo) => lane.solo == solo,
            TrackSetting::Pan(pan) => lane.pan == pan,
            TrackSetting::Guide(guide) => lane.guide == guide,
        };
        let track = track.clone();
        (!already).then(|| Self::untargeted(Op::SetTrack { track, setting }))
    }

    /// `op`, sans garde.
    const fn untargeted(op: Op) -> Self {
        Self {
            op,
            guard: Vec::new(),
        }
    }
}

/// Les pistes de nature `kind` dans `scene`.
fn count(scene: &Scene, kind: TrackKind) -> usize {
    scene
        .lanes()
        .iter()
        .filter(|lane| lane.kind == kind)
        .count()
}

/// Le nom d'une nature de piste, tel que l'écran le montre.
pub const fn kind_name(kind: TrackKind) -> &'static str {
    match kind {
        TrackKind::Video => "Vidéo",
        TrackKind::Audio => "Audio",
        TrackKind::Text => "Titres",
        TrackKind::Subtitle => "Sous-titres",
    }
}
