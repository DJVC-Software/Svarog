//! Les réglages d'une piste, que la même commande écrit (`tracks.rs`) :
//! chacun rend le précédent pour se défaire, et rien s'il y était déjà.

use crate::duck::Duck;
use crate::editor::kind::EditKind;
use crate::pan::Pan;
use crate::track::Track;
use crate::volume::Volume;

/// Un réglage de piste : le nom, muette, verrouillée, le volume, le solo,
/// le panoramique, le ducking, le marquage synthétique, la piste guide.
pub(super) enum Setting {
    Name(String),
    Muted(bool),
    Locked(bool),
    Volume(Volume),
    Solo(bool),
    Pan(Pan),
    Duck(Option<Duck>),
    Synthetic(bool),
    Guide(bool),
}

impl Setting {
    /// L'opération publique dont ce réglage est le corps : tous passent
    /// par la même commande, et l'agent les a demandés chacun par son nom.
    pub(super) const fn kind(&self) -> EditKind {
        match self {
            Self::Name(_) => EditKind::RenameTrack,
            Self::Muted(_) => EditKind::SetMuted,
            Self::Locked(_) => EditKind::SetLocked,
            Self::Volume(_) => EditKind::SetVolume,
            Self::Solo(_) => EditKind::SetSolo,
            Self::Pan(_) => EditKind::SetPan,
            Self::Duck(_) => EditKind::SetDuck,
            Self::Synthetic(_) => EditKind::SetSynthetic,
            Self::Guide(_) => EditKind::SetGuide,
        }
    }

    /// Écrit le réglage sur `track` et rend le précédent ; `None` s'il y
    /// était déjà, et rien n'est écrit.
    pub(super) fn write(&self, track: &mut Track) -> Option<Self> {
        match self {
            Self::Name(name) => (track.name != *name)
                .then(|| Self::Name(std::mem::replace(&mut track.name, name.clone()))),
            Self::Muted(muted) => (track.muted != *muted)
                .then(|| Self::Muted(std::mem::replace(&mut track.muted, *muted))),
            Self::Locked(locked) => (track.locked != *locked)
                .then(|| Self::Locked(std::mem::replace(&mut track.locked, *locked))),
            Self::Volume(volume) => (track.volume != *volume)
                .then(|| Self::Volume(std::mem::replace(&mut track.volume, *volume))),
            Self::Solo(solo) => {
                (track.solo != *solo).then(|| Self::Solo(std::mem::replace(&mut track.solo, *solo)))
            }
            Self::Pan(pan) => {
                (track.pan != *pan).then(|| Self::Pan(std::mem::replace(&mut track.pan, *pan)))
            }
            Self::Duck(duck) => {
                (track.duck != *duck).then(|| Self::Duck(std::mem::replace(&mut track.duck, *duck)))
            }
            Self::Synthetic(on) => (track.synthetic != *on)
                .then(|| Self::Synthetic(std::mem::replace(&mut track.synthetic, *on))),
            Self::Guide(on) => {
                (track.guide != *on).then(|| Self::Guide(std::mem::replace(&mut track.guide, *on)))
            }
        }
    }
}
