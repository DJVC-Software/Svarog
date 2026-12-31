//! Le montage de l'éditeur : insérer, écraser, scinder, rogner.
//!
//! Aucune des quatre n'a d'inverse exact simple : une insertion scinde le
//! clip qu'elle traverse et emporte la transition de sa coupe, ce qu'un
//! `ripple_delete` ne recompose pas ; un écrasement rogne, scinde ou
//! retire ce qu'il recouvre ; une scission n'a pas de jointure ; un
//! rognage emporte une transition sans ripple, et avec, les calques du
//! trou refermé. L'inverse est donc l'instantané des pistes touchées
//! (`timeline/snapshot.rs`) : la piste visée pour une insertion sans
//! ripple des autres pistes et pour un écrasement, O(k) pour ses k clips,
//! transitions et calques ; la pile entière pour une insertion qui recule
//! toutes les pistes, une scission et un rognage, qui se propagent aux
//! membres liés, O(n). Un rognage d'écart nul n'écrit rien et ne se garde
//! pas.

use crate::catalog::MediaLookup;
use crate::clip::Clip;
use crate::editor::Editor;
use crate::editor::command::{Applied, Command, restore_all, restore_track};
use crate::editor::kind::EditKind;
use crate::error::Error;
use crate::ids::{ClipId, TrackId};
use crate::timecode::Timecode;
use crate::timeline::{Insertion, Timeline, Trim};

/// [`Timeline::insert`].
struct Insert {
    clip: Clip,
    insertion: Insertion,
}

impl Command for Insert {
    type Output = ClipId;

    fn apply(&self, timeline: &mut Timeline) -> Result<Applied<ClipId>, Error> {
        let insert = |timeline: &mut Timeline| timeline.insert(self.clip.clone(), self.insertion);
        if self.insertion.ripple_all_tracks {
            restore_all(timeline, insert)
        } else {
            restore_track(timeline, self.insertion.track, insert)
        }
    }
}

/// [`Timeline::overwrite`].
struct Overwrite {
    track: TrackId,
    at: Timecode,
    clip: Clip,
}

impl Command for Overwrite {
    type Output = ClipId;

    fn apply(&self, timeline: &mut Timeline) -> Result<Applied<ClipId>, Error> {
        restore_track(timeline, self.track, |timeline| {
            timeline.overwrite(self.track, self.at, self.clip.clone())
        })
    }
}

/// [`Timeline::split`].
struct Split {
    track: TrackId,
    at: Timecode,
}

impl Command for Split {
    type Output = (ClipId, ClipId);

    fn apply(&self, timeline: &mut Timeline) -> Result<Applied<(ClipId, ClipId)>, Error> {
        restore_all(timeline, |timeline| timeline.split(self.track, self.at))
    }
}

/// [`Timeline::trim`], le média emprunté : l'inverse n'en a pas besoin.
struct TrimClip<'a, M> {
    clip: ClipId,
    trim: Trim,
    media: &'a M,
}

impl<M: MediaLookup> Command for TrimClip<'_, M> {
    type Output = ();

    fn apply(&self, timeline: &mut Timeline) -> Result<Applied<()>, Error> {
        if self.trim.delta.num() == 0 {
            // Rien n'est écrit ; le clip et le verrou se jugent quand même.
            timeline.trim(self.clip, self.trim, self.media)?;
            return Ok(((), None));
        }
        restore_all(timeline, |timeline| {
            timeline.trim(self.clip, self.trim, self.media)
        })
    }
}

impl Editor {
    /// [`Timeline::insert`] ; se défait en remettant la piste visée telle
    /// qu'elle était, ou la pile entière avec `ripple_all_tracks`.
    ///
    /// # Errors
    ///
    /// Celles de [`Timeline::insert`].
    pub fn insert(&mut self, clip: Clip, insertion: Insertion) -> Result<ClipId, Error> {
        let command = Insert { clip, insertion };
        self.history
            .execute(&mut self.timeline, &command, EditKind::Insert)
    }

    /// [`Timeline::overwrite`] ; se défait en remettant la piste telle
    /// qu'elle était.
    ///
    /// # Errors
    ///
    /// Celles de [`Timeline::overwrite`].
    pub fn overwrite(&mut self, track: TrackId, at: Timecode, clip: Clip) -> Result<ClipId, Error> {
        let command = Overwrite { track, at, clip };
        self.history
            .execute(&mut self.timeline, &command, EditKind::Overwrite)
    }

    /// [`Timeline::split`] ; se défait en remettant la pile entière telle
    /// qu'elle était, les moitiés droites et leur groupe compris.
    ///
    /// # Errors
    ///
    /// Celles de [`Timeline::split`].
    pub fn split(&mut self, track: TrackId, at: Timecode) -> Result<(ClipId, ClipId), Error> {
        self.history
            .execute(&mut self.timeline, &Split { track, at }, EditKind::Split)
    }

    /// [`Timeline::trim`] ; se défait en remettant la pile entière telle
    /// qu'elle était. Rien à défaire pour un écart nul.
    ///
    /// # Errors
    ///
    /// Celles de [`Timeline::trim`].
    pub fn trim(
        &mut self,
        clip: ClipId,
        trim: Trim,
        media: &impl MediaLookup,
    ) -> Result<(), Error> {
        let command = TrimClip { clip, trim, media };
        self.history
            .execute(&mut self.timeline, &command, EditKind::Trim)
    }
}

#[cfg(test)]
mod tests;
