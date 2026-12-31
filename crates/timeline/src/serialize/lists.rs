//! Les collections triées, écrites en listes : [`Markers`] et [`Regions`].
//!
//! Chacune s'écrit comme la liste que son `iter` donne — l'index par instant
//! se déduit de chaque élément, `at` ou `range.start`, et écrit à part il
//! pourrait le contredire — et se relit par son `insert`, qui refuse un
//! identifiant porté deux fois : un fichier n'a pas plus de droits qu'une
//! opération.

use crate::error::Error;
use crate::marker::{Marker, Markers};
use crate::region::{Region, Regions};

impl From<Markers> for Vec<Marker> {
    fn from(markers: Markers) -> Self {
        markers.into_sorted().collect()
    }
}

impl TryFrom<Vec<Marker>> for Markers {
    type Error = Error;

    /// Relit la liste par [`Markers::insert`] : l'ordre d'insertion est celui
    /// de la liste, et [`Error::DuplicateMarker`] refuse un identifiant porté
    /// deux fois.
    fn try_from(markers: Vec<Marker>) -> Result<Self, Error> {
        let mut collection = Self::new();
        for marker in markers {
            collection.insert(marker)?;
        }
        Ok(collection)
    }
}

impl From<Regions> for Vec<Region> {
    fn from(regions: Regions) -> Self {
        regions.into_sorted().collect()
    }
}

impl TryFrom<Vec<Region>> for Regions {
    type Error = Error;

    /// Relit la liste par [`Regions::insert`] : l'ordre d'insertion est celui
    /// de la liste, et [`Error::DuplicateRegion`] refuse un identifiant porté
    /// deux fois.
    fn try_from(regions: Vec<Region>) -> Result<Self, Error> {
        let mut collection = Self::new();
        for region in regions {
            collection.insert(region)?;
        }
        Ok(collection)
    }
}

#[cfg(test)]
mod tests {
    use std::error::Error as StdError;

    use crate::ids::IdGen;
    use crate::marker::MarkerColor;
    use crate::range::TimeRange;
    use crate::region::RegionKind;
    use crate::serialize::tests::refused;
    use crate::timecode::Timecode;

    use super::*;

    type TestResult = Result<(), Box<dyn StdError>>;

    /// Marqueur rouge sans note à `at` secondes.
    fn marker(ids: &mut IdGen, at: i64, label: &str) -> Result<Marker, Error> {
        Ok(Marker {
            id: ids.fresh()?,
            at: Timecode::new(at, 1)?,
            label: label.to_owned(),
            color: MarkerColor::Red,
            note: None,
        })
    }

    /// Région de deux secondes depuis `at` secondes.
    fn region(ids: &mut IdGen, at: i64, kind: RegionKind) -> Result<Region, Error> {
        Ok(Region {
            id: ids.fresh()?,
            range: TimeRange::new(Timecode::new(at, 1)?, Timecode::new(2, 1)?)?,
            label: "Chapitre".to_owned(),
            kind,
        })
    }

    #[test]
    fn markers_are_written_as_their_sorted_list_and_round_trip() -> TestResult {
        let mut ids = IdGen::new();
        let mut markers = Markers::new();
        let late = marker(&mut ids, 3, "late")?;
        let early = marker(&mut ids, 1, "early")?;
        markers.insert(late.clone())?;
        markers.insert(early.clone())?;
        let json = serde_json::to_string(&markers)?;
        assert_eq!(
            json,
            concat!(
                r#"[{"id":1,"at":"1/1","label":"early","color":"Red","note":null},"#,
                r#"{"id":0,"at":"3/1","label":"late","color":"Red","note":null}]"#
            ),
            "la liste est triée, pas dans l'ordre d'insertion"
        );
        assert_eq!(serde_json::from_str::<Markers>(&json)?, markers);
        let unsorted = serde_json::to_string(&[late, early])?;
        assert_eq!(
            serde_json::from_str::<Markers>(&unsorted)?,
            markers,
            "relue par insert, une liste dans le désordre trie"
        );
        let twins = json.replace(r#""id":1"#, r#""id":0"#);
        assert_eq!(
            refused::<Markers>(&twins),
            "marqueur MarkerId(0) déjà présent"
        );
        assert!(
            refused::<Markers>(&json.replace(r#""note":null}]"#, r#""note":null,"icon":"x"}]"#))
                .starts_with("unknown field `icon`")
        );
        Ok(())
    }

    #[test]
    fn regions_are_written_as_their_sorted_list_and_round_trip() -> TestResult {
        let mut ids = IdGen::new();
        let mut regions = Regions::new();
        regions.insert(region(&mut ids, 3, RegionKind::Chapter)?)?;
        regions.insert(region(&mut ids, 1, RegionKind::Todo)?)?;
        let json = serde_json::to_string(&regions)?;
        assert_eq!(
            json,
            concat!(
                r#"[{"id":1,"range":{"start":"1/1","duration":"2/1"},"label":"Chapitre","kind":"Todo"},"#,
                r#"{"id":0,"range":{"start":"3/1","duration":"2/1"},"label":"Chapitre","kind":"Chapter"}]"#
            )
        );
        assert_eq!(serde_json::from_str::<Regions>(&json)?, regions);
        let twins = json.replace(r#""id":1"#, r#""id":0"#);
        assert_eq!(
            refused::<Regions>(&twins),
            "région RegionId(0) déjà présente"
        );
        Ok(())
    }
}
