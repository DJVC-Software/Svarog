//! Les opérations dont chaque valeur a passé la frontière : ce que
//! `EditParams` devient une fois ses chaînes lues et jugées.

use svarog_timeline::{
    ClipId, MarkerId, MediaId, TimeRange, Timecode, TrackKind, Transition, Trim,
};

use crate::tools::rhythm::Snap;
use crate::tools::tracks::TrackRef;

use super::sound::Sound;
use super::{ClipSetting, Gesture, PendingMarker, Seen, TrackSetting};

/// La coupe qu'une opération de fondu nomme : une piste, un instant.
// Aucune dérivation : les deux appliqueurs la lisent sans la consommer et
// la reçoivent donc par référence, comme `place::insert` reçoit `Pending`.
pub(in crate::tools::timeline::edit) struct Cut {
    /// Piste où la coupe se trouve.
    pub(in crate::tools::timeline::edit) track: TrackRef,
    /// Instant de la coupe, où un clip finit et le suivant commence.
    pub(in crate::tools::timeline::edit) at: Timecode,
}

/// Le clip à créer : le média, la part jouée, et où il commence.
pub(in crate::tools::timeline::edit) struct Pending {
    /// Média joué.
    pub(in crate::tools::timeline::edit) media: MediaId,
    /// Part du média jouée, telle que l'appel l'écrit : ses bornes
    /// absentes se lisent sur le média, à l'opération (SV-430).
    pub(in crate::tools::timeline::edit) source: Span,
    /// Instant où le clip commence sur sa piste.
    pub(in crate::tools::timeline::edit) at: Timecode,
    /// Son réglé à la pose (SV-441).
    pub(in crate::tools::timeline::edit) sound: Sound,
}

/// La part d'un média qu'un clip joue, telle que l'appel l'écrit.
#[derive(Clone, Copy)]
pub(in crate::tools::timeline::edit) enum Span {
    /// La durée écrite, depuis `start` ou zéro : ce qu'elles disent,
    /// exactement.
    Written(TimeRange),
    /// Depuis `start` (zéro par défaut) jusqu'à la fin du média, arrondie à
    /// la trame d'en dessous.
    Rest(Option<Timecode>),
    /// La trame de la timeline qui commence à cet instant du média, figée
    /// pour cette durée sur la piste (SV-428).
    Frozen(Timecode, Timecode),
}

/// Une opération dont chaque valeur a passé la frontière.
pub(in crate::tools::timeline::edit) enum Op {
    /// Poser un clip et reculer ce qui suit, sur la piste, ou sur toutes
    /// si le drapeau le dit.
    Insert(Pending, TrackRef, bool),
    /// Poser un clip par-dessus, sur la piste nommée.
    Overwrite(Pending, TrackRef),
    /// Couper le clip que chaque instant traverse, instants rangés
    /// (SV-474).
    Split(TrackRef, Vec<Timecode>),
    /// Déplacer une borne d'un clip, et ce que l'appelant en a lu.
    Trim(ClipId, Trim, Option<Seen>),
    /// Déplacer un clip, vers une piste et un instant.
    Move(ClipId, TrackRef, Timecode),
    /// Faire glisser la source d'un clip, et ce que l'appelant en a lu.
    Slip(ClipId, Timecode, Option<Seen>),
    /// Déplacer un clip en rognant ses voisins, et ce que l'appelant en a
    /// lu.
    Slide(ClipId, Timecode, Option<Seen>),
    /// Retirer un clip et avancer ce qui suivait.
    RippleDelete(TrackRef, ClipId),
    /// Vider un intervalle d'une piste.
    Lift(TrackRef, TimeRange),
    /// Vider un intervalle de toutes les pistes.
    Extract(TimeRange),
    /// Ajouter une piste.
    AddTrack(TrackKind, String),
    /// Retirer une piste.
    RemoveTrack(TrackRef),
    /// Poser un fondu sur une coupe.
    SetTransition(Cut, Transition),
    /// Retirer le fondu d'une coupe.
    RemoveTransition(Cut),
    /// Régler une piste, un champ ou plusieurs (SV-474).
    SetTrack(TrackRef, Vec<TrackSetting>),
    /// Régler la lecture d'un clip.
    SetClip(ClipId, ClipSetting),
    /// Lier des clips.
    Link(Vec<ClipId>),
    /// Délier un clip.
    Unlink(ClipId),
    /// Poser un marqueur.
    SetMarker(PendingMarker),
    /// Retirer un marqueur.
    RemoveMarker(MarkerId),
    /// Jouer plusieurs opérations en un pas.
    Gesture(Gesture),
    /// Une opération dont la position s'aimante sur la musique (SV-452),
    /// résolue avant la commande (`edit/snap.rs`).
    Snapped(Box<Op>, Snap),
}

impl Op {
    /// L'opération, sa position à aimanter par `snap` s'il y en a un.
    pub(in crate::tools::timeline::edit) fn snapped(self, snap: Option<Snap>) -> Self {
        match snap {
            Some(snap) => Self::Snapped(Box::new(self), snap),
            None => self,
        }
    }
}
