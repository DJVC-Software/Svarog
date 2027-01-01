//! L'éditeur : une timeline et l'historique de ce qu'on lui a fait, pour
//! défaire et refaire.
//!
//! La timeline ne sait rien de l'historique : elle applique une opération
//! et n'en garde pas trace. L'éditeur les assemble — chaque opération
//! publique de la timeline y a sa méthode, même signature, même résultat,
//! qui passe par une commande (`command`) dont l'historique (`history`)
//! garde l'inverse. Les opérations vivent dans les sous-modules, par
//! responsabilité : `tracks` ajoute, retire et règle une piste, `cuts`
//! pose et retire une transition, `layers` pose, modifie et retire un
//! calque, `clips` pose, retire, lie et délie des clips, `edit` insère,
//! écrase, scinde et rogne, `playback` active, désactive un clip ou
//! change sa vitesse, `remove` retire un clip ou un intervalle,
//! `reposition` déplace un clip, sa source ou sa place entre ses voisins,
//! `annotations` pose et retire marqueurs et régions, `gestures` coupe
//! des pistes à un instant ou retire une sélection de clips en un seul
//! pas (SV-274), `batch` joue un lot d'opérations quelconques en un pas
//! (SV-403), la sélection par un groupe (`group`), et `ids` tire un
//! identifiant ou prête le générateur — les deux seules choses qui ne se
//! défont pas. `history` porte de même ce que l'éditeur offre de son
//! historique : défaire, refaire, et, sans rien parcourir, les deux rangs
//! qui disent ce qu'il reste de chaque côté, le nom de l'opération qui y
//! tomberait la première, et la révision, qui avance à chaque écriture.
//!
//! L'inverse est exact quand il se calcule simplement — retirer ce qui a
//! été posé, remettre ce qui a été retiré, glisser de l'écart opposé —, et
//! un instantané des pistes touchées sinon (`timeline/snapshot.rs`) :
//! chaque méthode dit lequel, et ce qu'il coûte. Le générateur
//! d'identifiants ne remonte jamais : un identifiant servi ne ressert pas,
//! et refaire remet ce qui avait été fait sous les mêmes identifiants,
//! sans en tirer. La propriété — toute séquence d'opérations puis autant
//! de retours en arrière rend la timeline à son état initial, pistes,
//! marqueurs, régions et liens ; refaire rend l'état d'après — se tient
//! sous `proptest` (`property`).

use std::num::NonZeroUsize;

use crate::timeline::Timeline;

pub use self::batch::BatchRefusal;
use self::history::History;
pub use self::ramp::SpeedRamp;

mod added;
mod annotations;
mod batch;
mod clips;
mod command;
mod cuts;
mod edit;
mod gestures;
mod group;
mod history;
mod ids;
pub(crate) mod kind;
mod layers;
mod look;
mod master;
mod mix;
mod nest;
mod playback;
#[cfg(test)]
mod property;
mod ramp;
mod remove;
mod reposition;
mod setting;
mod steady;
#[cfg(test)]
mod tests;
mod tracks;

/// Une timeline et l'historique de ce qu'on lui a fait.
///
/// La timeline se lit par [`Editor::timeline`] et ne s'écrit que par les
/// méthodes de l'éditeur, une par opération de [`Timeline`], que
/// [`Editor::undo`] et [`Editor::redo`] défont et refont dans l'ordre.
///
/// ```
/// use std::num::{NonZeroU32, NonZeroUsize};
///
/// use svarog_timeline::{
///     EditKind, Editor, Error, FrameRate, HistoryError, Timeline, TimelineSettings, TrackKind,
/// };
///
/// # fn main() -> Result<(), Box<dyn std::error::Error>> {
/// let time_base = NonZeroU32::new(48_000).ok_or(Error::ZeroDenominator)?;
/// let settings = TimelineSettings::new(time_base, FrameRate::FPS_25, (1_920, 1_080))?;
/// let limit = NonZeroUsize::new(100).ok_or("limite nulle")?;
/// let mut editor = Editor::new(Timeline::new(settings), limit);
/// let video = editor.add_track(TrackKind::Video, "V1")?;
/// editor.rename_track(video, "Caméra A")?;
/// let name = |editor: &Editor| editor.timeline().track(video).map(|track| track.name.clone());
/// assert_eq!(name(&editor).as_deref(), Some("Caméra A"));
/// // Chaque retour en arrière défait une opération, dans l'ordre inverse,
/// // et la nomme — l'opération défaite, non l'inverse joué.
/// assert_eq!(editor.undo()?, EditKind::RenameTrack);
/// assert_eq!(name(&editor).as_deref(), Some("V1"));
/// assert_eq!(editor.undo()?, EditKind::AddTrack);
/// assert!(editor.timeline().tracks().is_empty());
/// assert_eq!(editor.undo(), Err(HistoryError::NothingToUndo.into()));
/// // Refaire remet la piste sous le même identifiant, et la nomme de même.
/// assert_eq!(editor.redo()?, EditKind::AddTrack);
/// assert_eq!(name(&editor).as_deref(), Some("V1"));
/// # Ok(())
/// # }
/// ```
#[derive(Debug)]
pub struct Editor {
    timeline: Timeline,
    history: History,
}

impl Editor {
    /// Éditeur de `timeline`, sans rien à défaire, qui remonte jusqu'à
    /// `limit` opérations : au-delà, la plus ancienne est oubliée.
    #[must_use]
    pub fn new(timeline: Timeline, limit: NonZeroUsize) -> Self {
        Self {
            timeline,
            history: History::new(limit),
        }
    }

    /// La timeline, en lecture.
    #[must_use]
    pub const fn timeline(&self) -> &Timeline {
        &self.timeline
    }
}
