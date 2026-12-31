//! Les replacements de l'éditeur : déplacer un clip, faire glisser sa
//! source, le faire glisser entre ses voisins.
//!
//! Glisser la source (`slip`) et glisser entre les voisins (`slide`) se
//! défont en glissant de l'écart opposé, exact et O(log n) : les deux
//! sont des rognages en rationnel exact qui ne touchent ni aux
//! transitions ni aux liens, et ce que le média bornait à l'aller le
//! borne au retour. Le média, que la timeline ne garde pas, est cloné
//! dans la commande pour que l'inverse l'ait : une
//! [`MediaRef`](crate::MediaRef) ou un [`MediaCatalog`]. Déplacer
//! (`move_clip`) emporte les transitions des coupes quittées, ce qu'un
//! déplacement en sens inverse ne repose pas : l'inverse est l'instantané
//! de la pile entière (`timeline/snapshot.rs`), O(n), les membres liés
//! suivant chacun sur sa piste ; le média n'est qu'emprunté. Un écart
//! nul, ou un déplacement vers sa propre place, n'écrit rien et ne se
//! garde pas.

use crate::catalog::{MediaCatalog, MediaLookup};
use crate::editor::Editor;
use crate::editor::command::{Applied, Command, Inverse, restore_all};
use crate::editor::kind::EditKind;
use crate::error::Error;
use crate::ids::ClipId;
use crate::timecode::Timecode;
use crate::timeline::{Move, Timeline};

/// [`Timeline::move_clip`], le média emprunté : l'inverse n'en a pas
/// besoin.
struct MoveClip<'a, M> {
    clip: ClipId,
    to: Move,
    media: &'a M,
}

impl<M: MediaLookup> Command for MoveClip<'_, M> {
    type Output = ();

    fn apply(&self, timeline: &mut Timeline) -> Result<Applied<()>, Error> {
        let already_there = timeline
            .track(self.to.track)
            .and_then(|track| track.clip_at(self.to.at))
            .is_some_and(|clip| clip.id == self.clip && clip.position == self.to.at);
        if already_there {
            // Rien n'est écrit ; le clip, les verrous et le média se jugent
            // quand même.
            timeline.move_clip(self.clip, self.to, self.media)?;
            return Ok(((), None));
        }
        restore_all(timeline, |timeline| {
            timeline.move_clip(self.clip, self.to, self.media)
        })
    }
}

/// [`Timeline::slip`], le média cloné : l'inverse glisse de l'écart
/// opposé dans le même média.
struct Slip<M> {
    clip: ClipId,
    delta: Timecode,
    media: M,
}

impl<M: MediaLookup + Clone + Send + 'static> Command for Slip<M> {
    type Output = ();

    fn apply(&self, timeline: &mut Timeline) -> Result<Applied<()>, Error> {
        timeline.slip(self.clip, self.delta, &self.media)?;
        let inverse = opposite(self.delta)?.map(|delta| {
            let inverse: Inverse = Box::new(Self {
                clip: self.clip,
                delta,
                media: self.media.clone(),
            });
            inverse
        });
        Ok(((), inverse))
    }
}

/// [`Timeline::slide`], le catalogue cloné : l'inverse glisse de l'écart
/// opposé entre les mêmes voisins.
struct Slide {
    clip: ClipId,
    delta: Timecode,
    catalog: MediaCatalog,
}

impl Command for Slide {
    type Output = ();

    fn apply(&self, timeline: &mut Timeline) -> Result<Applied<()>, Error> {
        timeline.slide(self.clip, self.delta, &self.catalog)?;
        let inverse = opposite(self.delta)?.map(|delta| {
            let inverse: Inverse = Box::new(Self {
                clip: self.clip,
                delta,
                catalog: self.catalog.clone(),
            });
            inverse
        });
        Ok(((), inverse))
    }
}

/// `-delta` ; `None` pour un écart nul, qui n'a rien écrit.
///
/// # Errors
///
/// [`Error::Overflow`] si `-delta` sort de l'étendue de [`Timecode`], ce
/// qui ne se produit pas sur un écart qu'une source a admis : une source
/// commence à zéro.
fn opposite(delta: Timecode) -> Result<Option<Timecode>, Error> {
    if delta.num() == 0 {
        return Ok(None);
    }
    delta.checked_mul(-1).map(Some)
}

impl Editor {
    /// [`Timeline::move_clip`] ; se défait en remettant la pile entière
    /// telle qu'elle était. Rien à défaire pour un déplacement vers sa
    /// propre place.
    ///
    /// # Errors
    ///
    /// Celles de [`Timeline::move_clip`].
    pub fn move_clip(
        &mut self,
        clip: ClipId,
        to: Move,
        media: &impl MediaLookup,
    ) -> Result<(), Error> {
        let command = MoveClip { clip, to, media };
        self.history
            .execute(&mut self.timeline, &command, EditKind::MoveClip)
    }

    /// [`Timeline::slip`] ; se défait en glissant de l'écart opposé, dans
    /// le même média, cloné. Rien à défaire pour un écart nul.
    ///
    /// # Errors
    ///
    /// Celles de [`Timeline::slip`].
    pub fn slip<M: MediaLookup + Clone + Send + 'static>(
        &mut self,
        clip: ClipId,
        delta: Timecode,
        media: &M,
    ) -> Result<(), Error> {
        let command = Slip {
            clip,
            delta,
            media: media.clone(),
        };
        self.history
            .execute(&mut self.timeline, &command, EditKind::Slip)
    }

    /// [`Timeline::slide`] ; se défait en glissant de l'écart opposé, avec
    /// le même catalogue, cloné. Rien à défaire pour un écart nul.
    ///
    /// # Errors
    ///
    /// Celles de [`Timeline::slide`].
    pub fn slide(
        &mut self,
        clip: ClipId,
        delta: Timecode,
        catalog: &MediaCatalog,
    ) -> Result<(), Error> {
        let command = Slide {
            clip,
            delta,
            catalog: catalog.clone(),
        };
        self.history
            .execute(&mut self.timeline, &command, EditKind::Slide)
    }
}

#[cfg(test)]
mod tests;
