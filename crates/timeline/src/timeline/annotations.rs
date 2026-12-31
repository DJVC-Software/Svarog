//! Ce que la timeline porte hors des pistes : marqueurs et régions.
//!
//! Les deux collections gardent leurs règles elles-mêmes (identifiants
//! uniques, ordre par instant) : la timeline les prête en écriture sans
//! rien y ajouter.

use crate::marker::Markers;
use crate::region::Regions;
use crate::timeline::Timeline;

impl Timeline {
    /// Marqueurs, par position croissante.
    #[must_use]
    pub const fn markers(&self) -> &Markers {
        &self.markers
    }

    /// Marqueurs en écriture : [`Markers::insert`], [`Markers::remove`].
    pub const fn markers_mut(&mut self) -> &mut Markers {
        &mut self.markers
    }

    /// Régions, par instant de début croissant.
    #[must_use]
    pub const fn regions(&self) -> &Regions {
        &self.regions
    }

    /// Régions en écriture : [`Regions::insert`], [`Regions::remove`].
    pub const fn regions_mut(&mut self) -> &mut Regions {
        &mut self.regions
    }
}

#[cfg(test)]
mod tests {
    use crate::error::Error;
    use crate::marker::{Marker, MarkerColor};
    use crate::range::TimeRange;
    use crate::region::{Region, RegionKind};
    use crate::timecode::Timecode;
    use crate::timeline::tests::timeline;

    type TestResult = Result<(), Error>;

    #[test]
    fn markers_and_regions_are_written_through_the_timeline_with_its_ids() -> TestResult {
        let mut timeline = timeline()?;
        let marker = Marker {
            id: timeline.fresh()?,
            at: Timecode::new(2, 1)?,
            label: "Vérifier la voix".to_owned(),
            color: MarkerColor::Red,
            note: None,
        };
        timeline.markers_mut().insert(marker.clone())?;
        let region = Region {
            id: timeline.fresh()?,
            range: TimeRange::new(Timecode::new(0, 1)?, Timecode::new(5, 1)?)?,
            label: "Introduction".to_owned(),
            kind: RegionKind::Chapter,
        };
        timeline.regions_mut().insert(region.clone())?;
        assert_eq!(timeline.markers().iter().collect::<Vec<_>>(), [&marker]);
        assert_eq!(timeline.regions().iter().collect::<Vec<_>>(), [&region]);
        assert_ne!(
            format!("{:?}", marker.id),
            format!("{:?}", region.id),
            "un seul compteur pour toutes les familles"
        );
        assert_eq!(
            timeline.duration(),
            Timecode::new(0, 1)?,
            "ni marqueur ni région n'allonge la timeline"
        );
        timeline.check_invariants()?;
        assert_eq!(timeline.markers_mut().remove(marker.id), Some(marker));
        assert_eq!(timeline.regions_mut().remove(region.id), Some(region));
        assert_eq!(timeline.markers().iter().count(), 0);
        assert_eq!(timeline.regions().iter().count(), 0);
        Ok(())
    }
}
