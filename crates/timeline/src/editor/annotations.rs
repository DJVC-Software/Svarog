//! Les marqueurs et les régions de l'éditeur : poser, retirer.
//!
//! Poser se défait en retirant par identifiant, retirer en reposant ce qui
//! a été retiré, en O(m) pour m annotations. L'inverse d'un marqueur est
//! exact : retiré, il revient à son rang parmi ceux de son instant
//! (`marker/rank.rs`), l'ordre au même instant se voyant. Celui d'une
//! région ne l'est que si aucune autre ne commence au même instant
//! qu'elle : retirée, elle revient après celles-là. Aucun outil ne retire
//! de région.
//! Retirer ce qui n'y est pas n'écrit rien et ne se garde pas.

use crate::editor::Editor;
use crate::editor::command::{Applied, Command, silent};
use crate::editor::kind::EditKind;
use crate::error::Error;
use crate::ids::{MarkerId, RegionId};
use crate::marker::Marker;
use crate::region::Region;
use crate::timeline::Timeline;

/// [`Markers::insert`](crate::Markers::insert), ou le retour d'un retrait.
struct AddMarker {
    marker: Marker,
    /// Le rang parmi les marqueurs de son instant, celui d'avant le
    /// retrait que cette pose défait ; `None`, après eux.
    rank: Option<usize>,
}

impl Command for AddMarker {
    type Output = ();

    fn apply(&self, timeline: &mut Timeline) -> Result<Applied<()>, Error> {
        let markers = timeline.markers_mut();
        match self.rank {
            Some(rank) => markers.insert_at(self.marker.clone(), rank),
            None => markers.insert(self.marker.clone()),
        }?;
        let id = self.marker.id;
        Ok(((), Some(silent(RemoveMarker { id }))))
    }
}

/// [`Markers::remove`](crate::Markers::remove).
struct RemoveMarker {
    id: MarkerId,
}

impl Command for RemoveMarker {
    type Output = Option<Marker>;

    fn apply(&self, timeline: &mut Timeline) -> Result<Applied<Option<Marker>>, Error> {
        let removed = timeline.markers_mut().remove_ranked(self.id);
        let inverse = removed.clone().map(|(marker, rank)| {
            let rank = Some(rank);
            silent(AddMarker { marker, rank })
        });
        Ok((removed.map(|(marker, _)| marker), inverse))
    }
}

/// [`Regions::insert`](crate::Regions::insert).
struct AddRegion {
    region: Region,
}

impl Command for AddRegion {
    type Output = ();

    fn apply(&self, timeline: &mut Timeline) -> Result<Applied<()>, Error> {
        timeline.regions_mut().insert(self.region.clone())?;
        let id = self.region.id;
        Ok(((), Some(silent(RemoveRegion { id }))))
    }
}

/// [`Regions::remove`](crate::Regions::remove).
struct RemoveRegion {
    id: RegionId,
}

impl Command for RemoveRegion {
    type Output = Option<Region>;

    fn apply(&self, timeline: &mut Timeline) -> Result<Applied<Option<Region>>, Error> {
        let removed = timeline.regions_mut().remove(self.id);
        let inverse = removed.clone().map(|region| silent(AddRegion { region }));
        Ok((removed, inverse))
    }
}

impl Editor {
    /// [`Markers::insert`](crate::Markers::insert) ; se défait en retirant
    /// le marqueur.
    ///
    /// # Errors
    ///
    /// Celles de [`Markers::insert`](crate::Markers::insert).
    pub fn add_marker(&mut self, marker: Marker) -> Result<(), Error> {
        let command = AddMarker { marker, rank: None };
        self.history
            .execute(&mut self.timeline, &command, EditKind::AddMarker)
    }

    /// [`Markers::remove`](crate::Markers::remove) ; se défait en reposant
    /// le marqueur à son rang parmi ceux de son instant. Rien à défaire si
    /// aucun marqueur ne porte `id`.
    pub fn remove_marker(&mut self, id: MarkerId) -> Option<Marker> {
        // `RemoveMarker` ne refuse rien : un marqueur absent rend `None`
        // sans rien écrire.
        self.history
            .execute(
                &mut self.timeline,
                &RemoveMarker { id },
                EditKind::RemoveMarker,
            )
            .unwrap_or(None)
    }

    /// [`Regions::insert`](crate::Regions::insert) ; se défait en retirant
    /// la région.
    ///
    /// # Errors
    ///
    /// Celles de [`Regions::insert`](crate::Regions::insert).
    pub fn add_region(&mut self, region: Region) -> Result<(), Error> {
        self.history.execute(
            &mut self.timeline,
            &AddRegion { region },
            EditKind::AddRegion,
        )
    }

    /// [`Regions::remove`](crate::Regions::remove) ; se défait en reposant
    /// la région. Rien à défaire si aucune région ne porte `id`.
    pub fn remove_region(&mut self, id: RegionId) -> Option<Region> {
        // `RemoveRegion` ne refuse rien : une région absente rend `None`
        // sans rien écrire.
        self.history
            .execute(
                &mut self.timeline,
                &RemoveRegion { id },
                EditKind::RemoveRegion,
            )
            .unwrap_or(None)
    }
}

#[cfg(test)]
mod tests {
    use crate::editor::tests::{editor, marker, region, shape};
    use crate::error::HistoryError;
    use crate::timecode::Timecode;

    use super::*;

    type TestResult = Result<(), Error>;

    /// Un marqueur en 2 s et un chapitre sur `[0, 5)`, posés.
    fn annotated(editor: &mut Editor) -> Result<(Marker, Region), Error> {
        let marker = marker(editor, Timecode::new(2, 1)?)?;
        let region = region(editor, Timecode::new(0, 1)?, Timecode::new(5, 1)?)?;
        editor.add_marker(marker.clone())?;
        editor.add_region(region.clone())?;
        Ok((marker, region))
    }

    #[test]
    fn markers_and_regions_undo_by_removing_and_putting_back() -> TestResult {
        let mut editor = editor()?;
        let bare = shape(editor.timeline());
        let (marker, region) = annotated(&mut editor)?;
        let annotated = shape(editor.timeline());
        assert_eq!(editor.remove_marker(marker.id), Some(marker));
        assert_eq!(editor.remove_region(region.id), Some(region));
        assert_eq!(shape(editor.timeline()), bare);
        editor.undo()?;
        editor.undo()?;
        assert_eq!(shape(editor.timeline()), annotated);
        editor.undo()?;
        editor.undo()?;
        assert_eq!(shape(editor.timeline()), bare);
        editor.redo()?;
        editor.redo()?;
        assert_eq!(shape(editor.timeline()), annotated);
        editor.redo()?;
        editor.redo()?;
        assert_eq!(shape(editor.timeline()), bare);
        assert_eq!(editor.redo(), Err(HistoryError::NothingToRedo.into()));
        Ok(())
    }

    /// Deux marqueurs au même instant : retirer le premier puis défaire le
    /// remet devant le second, à son rang, et refaire le retire de nouveau.
    /// L'ordre au même instant se voit ([`Markers::iter`](crate::Markers::iter)),
    /// et l'égalité des marqueurs le compare.
    ///
    /// Tue : le retour d'un retrait qui repose le marqueur après ceux de son
    /// instant.
    #[test]
    fn a_removed_marker_comes_back_at_its_rank_among_those_of_its_instant() -> TestResult {
        let mut editor = editor()?;
        let at = Timecode::new(2, 1)?;
        let (first, second) = (marker(&mut editor, at)?, marker(&mut editor, at)?);
        editor.add_marker(first.clone())?;
        editor.add_marker(second.clone())?;
        let both = shape(editor.timeline());
        assert_eq!(editor.remove_marker(first.id), Some(first.clone()));
        let without = shape(editor.timeline());
        editor.undo()?;
        let ids: Vec<MarkerId> = editor.timeline().markers().iter().map(|m| m.id).collect();
        assert_eq!(ids, [first.id, second.id]);
        assert_eq!(shape(editor.timeline()), both);
        editor.redo()?;
        assert_eq!(shape(editor.timeline()), without);
        Ok(())
    }

    #[test]
    fn a_refused_or_empty_annotation_write_leaves_what_could_be_redone() -> TestResult {
        let mut editor = editor()?;
        let (marker, region) = annotated(&mut editor)?;
        let annotated = shape(editor.timeline());
        editor.undo()?;
        editor.undo()?;
        assert_eq!(
            editor.remove_marker(marker.id),
            None,
            "déjà retiré par le retour"
        );
        assert_eq!(editor.remove_region(region.id), None);
        editor.redo()?;
        assert_eq!(
            editor.add_marker(marker.clone()),
            Err(Error::DuplicateMarker { id: marker.id })
        );
        editor.redo()?;
        assert_eq!(
            shape(editor.timeline()),
            annotated,
            "ni un retrait sans effet ni un refus ne ferment ce qui pouvait se refaire"
        );
        Ok(())
    }
}
