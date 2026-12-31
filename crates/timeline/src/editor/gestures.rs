//! Les gestes de l'éditeur : plusieurs opérations de la timeline en un seul
//! pas d'historique (SV-274) — couper des pistes à un instant, retirer une
//! sélection de clips en refermant ou en laissant leurs trous.
//!
//! **Une sélection est un [`Group`]** d'une commande par clip, que défait
//! l'instantané de sa seule piste, O(k) par clip : un refus sur l'un
//! n'écrit rien, sur aucun (`group.rs`).
//!
//! **Une coupe de plusieurs pistes est une seule commande**, [`SplitAll`].
//! Chaque coupe se propage aux membres liés et ne se défait donc que par
//! l'instantané de la pile entière, comme [`Editor::split`] : un groupe en
//! garderait un par piste coupée, dans le pas puis dans son refait. La
//! commande en prend un seul, avant la première coupe ; il défait le geste
//! entier, son inverse le refait à l'identique, et il reprend tout sur le
//! refus d'une coupe après d'autres.
//!
//! Chaque coupe ou retrait nomme sa piste ou son clip et le juge sur l'état
//! que les précédents ont laissé : une coupe propagée à un membre lié a
//! déjà coupé sa piste, où l'instant tombe alors sur une borne ; un clip
//! nommé deux fois n'est plus là au second retrait.

use crate::editor::Editor;
use crate::editor::command::{Applied, Command, Restore, restore_track};
use crate::editor::group::Group;
use crate::editor::kind::EditKind;
use crate::error::Error;
use crate::ids::{ClipId, TrackId};
use crate::timecode::Timecode;
use crate::timeline::Timeline;

/// [`Timeline::split`] en `at` sur chacune des `tracks` qu'un clip y
/// traverse, sous un seul instantané de la pile.
struct SplitAll<'a> {
    tracks: &'a [TrackId],
    at: Timecode,
}

impl Command for SplitAll<'_> {
    /// Les deux moitiés de chaque clip coupé sur une piste nommée.
    type Output = Vec<(ClipId, ClipId)>;

    fn apply(&self, timeline: &mut Timeline) -> Result<Applied<Self::Output>, Error> {
        let before = timeline.snapshot_all();
        match self.cut_each(timeline) {
            Ok(halves) if halves.is_empty() => Ok((halves, None)),
            Ok(halves) => Ok((halves, Some(Box::new(Restore(before))))),
            Err(refusal) => {
                timeline.restore(&before)?;
                Err(refusal)
            }
        }
    }
}

impl SplitAll<'_> {
    /// Coupe, dans l'ordre, chaque piste que l'instant traverse, et rend
    /// les moitiés ; s'arrête au premier refus, sans défaire.
    ///
    /// # Errors
    ///
    /// Ceux de [`Timeline::to_cut`] et de [`Timeline::split`].
    fn cut_each(&self, timeline: &mut Timeline) -> Result<Vec<(ClipId, ClipId)>, Error> {
        let mut halves = Vec::new();
        for &track in self.tracks {
            if timeline.to_cut(track, self.at)? {
                halves.push(timeline.split(track, self.at)?);
            }
        }
        Ok(halves)
    }
}

/// [`Timeline::ripple_delete`] d'un clip, sur la piste qui le porte.
struct RippleDeleteClip(ClipId);

impl Command for RippleDeleteClip {
    type Output = ();

    fn apply(&self, timeline: &mut Timeline) -> Result<Applied<()>, Error> {
        let clip = self.0;
        let track = timeline.track_of(clip).ok_or(Error::UnknownClip { clip })?;
        restore_track(timeline, track, |timeline| {
            timeline.ripple_delete(track, clip).map(drop)
        })
    }
}

/// [`Timeline::lift_clip`] : un clip retiré, son trou laissé.
struct LiftClip(ClipId);

impl Command for LiftClip {
    type Output = ();

    fn apply(&self, timeline: &mut Timeline) -> Result<Applied<()>, Error> {
        let clip = self.0;
        let track = timeline.track_of(clip).ok_or(Error::UnknownClip { clip })?;
        restore_track(timeline, track, |timeline| timeline.lift_clip(clip))
    }
}

impl Editor {
    /// Coupe en `at`, sur chacune des pistes `tracks` dans l'ordre donné,
    /// le clip que l'instant traverse, et rend les deux moitiés de chaque
    /// clip coupé, gauche puis droite, dans cet ordre ; un seul pas
    /// d'historique, qu'un retour défait entier.
    ///
    /// Une piste où rien ne traverse `at` — vide à cet instant, ou sur une
    /// coupe — n'a rien à couper et n'écrit rien. Un clip lié se coupe avec
    /// ses membres, comme par [`Editor::split`] : la piste d'un membre,
    /// nommée ensuite, n'a plus rien à couper, et ses moitiés ne sont pas
    /// rendues. Un membre se coupe ainsi même sur une piste verrouillée,
    /// [`Timeline::split`] ne jugeant pas le verrou ; une piste verrouillée
    /// nommée est refusée. Aucune piste coupée : rien n'est écrit, ni
    /// gardé.
    ///
    /// # Errors
    ///
    /// [`GridError::OffFrame`](crate::GridError::OffFrame) si `at` est
    /// entre deux trames, jugé avant toute piste, `tracks` vide compris ;
    /// [`Error::UnknownTrack`] pour une piste que rien ne porte, et
    /// [`Error::TrackLocked`] pour une piste verrouillée, qu'il y ait ou non
    /// de quoi couper, sur elle comme ailleurs ; ceux de [`Timeline::split`]
    /// sur une piste coupée. Rien n'est écrit sur refus, sur aucune piste.
    pub fn split_all(
        &mut self,
        tracks: &[TrackId],
        at: Timecode,
    ) -> Result<Vec<(ClipId, ClipId)>, Error> {
        self.timeline.on_grid(at)?;
        let command = SplitAll { tracks, at };
        self.history
            .execute(&mut self.timeline, &command, EditKind::SplitAll)
    }

    /// Retire chacun des `clips`, dans l'ordre donné, en refermant son trou
    /// sur sa piste, comme [`Editor::ripple_delete`] ; un seul pas
    /// d'historique, qu'un retour défait entier.
    ///
    /// # Errors
    ///
    /// [`Error::UnknownClip`] pour un clip qu'aucune piste ne porte au
    /// moment de son retrait, un clip nommé deux fois compris ; ceux de
    /// [`Timeline::ripple_delete`]. Rien n'est écrit sur refus, pour aucun
    /// clip.
    pub fn ripple_delete_clips(&mut self, clips: &[ClipId]) -> Result<(), Error> {
        let group = Group(clips.iter().copied().map(RippleDeleteClip).collect());
        self.history
            .execute(&mut self.timeline, &group, EditKind::RippleDeleteClips)
            .map(drop)
    }

    /// Retire chacun des `clips`, dans l'ordre donné, en laissant son trou,
    /// comme [`Editor::lift`] sur l'intervalle qu'il occupe, mais sans juger
    /// cet intervalle sur la trame : un clip posé hors trame avant SV-266 se
    /// lève comme il se retire par [`Editor::ripple_delete_clips`]. Un seul
    /// pas d'historique, qu'un retour défait entier.
    ///
    /// # Errors
    ///
    /// [`Error::UnknownClip`] pour un clip qu'aucune piste ne porte au
    /// moment de son retrait, un clip nommé deux fois compris ;
    /// [`Error::TrackLocked`] pour un clip d'une piste verrouillée. Rien
    /// n'est écrit sur refus, pour aucun clip.
    pub fn lift_clips(&mut self, clips: &[ClipId]) -> Result<(), Error> {
        let group = Group(clips.iter().copied().map(LiftClip).collect());
        self.history
            .execute(&mut self.timeline, &group, EditKind::LiftClips)
            .map(drop)
    }
}

#[cfg(test)]
mod tests;
