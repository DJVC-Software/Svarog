//! L'ordre par position quel que soit l'ordre d'insertion, le retrait par
//! identifiant, le refus d'un doublon et sa détection après coup.

use proptest::prelude::*;

use crate::ids::IdGen;

use super::*;

type TestResult = Result<(), Error>;

fn marker(ids: &mut IdGen, at: (i64, u32), label: &str) -> Result<Marker, Error> {
    Ok(Marker {
        id: ids.fresh()?,
        at: Timecode::new(at.0, at.1)?,
        label: label.to_owned(),
        color: MarkerColor::Blue,
        note: None,
    })
}

fn labels(markers: &Markers) -> Vec<&str> {
    markers.iter().map(|marker| marker.label.as_str()).collect()
}

#[test]
fn iteration_is_by_position_whatever_the_insertion_order() -> TestResult {
    let mut ids = IdGen::new();
    let mut markers = Markers::new();
    markers.insert(marker(&mut ids, (3, 1), "third")?)?;
    markers.insert(marker(&mut ids, (1, 2), "first")?)?;
    markers.insert(marker(&mut ids, (1, 1), "second")?)?;
    assert_eq!(labels(&markers), ["first", "second", "third"]);
    let mut seen = Vec::new();
    for marker in &markers {
        seen.push(marker.label.as_str());
    }
    assert_eq!(seen, labels(&markers), "une boucle voit le même ordre");
    Ok(())
}

#[test]
fn two_markers_at_the_same_instant_are_both_kept_in_insertion_order() -> TestResult {
    let mut ids = IdGen::new();
    let mut markers = Markers::new();
    markers.insert(marker(&mut ids, (1, 1), "later")?)?;
    markers.insert(marker(&mut ids, (1, 2), "earlier")?)?;
    // 2/4 est le même instant que 1/2 : même groupe, après le premier.
    markers.insert(marker(&mut ids, (2, 4), "earlier again")?)?;
    assert_eq!(labels(&markers), ["earlier", "earlier again", "later"]);
    Ok(())
}

#[test]
fn remove_by_id_gives_the_marker_back_and_keeps_the_others() -> TestResult {
    let mut ids = IdGen::new();
    let mut markers = Markers::new();
    let doomed = marker(&mut ids, (1, 2), "doomed")?;
    markers.insert(marker(&mut ids, (1, 2), "twin")?)?;
    markers.insert(doomed.clone())?;
    markers.insert(marker(&mut ids, (2, 1), "later")?)?;
    assert_eq!(markers.remove(doomed.id), Some(doomed.clone()));
    assert_eq!(labels(&markers), ["twin", "later"]);
    assert_eq!(
        markers.remove(doomed.id),
        None,
        "un retrait ne se rejoue pas"
    );
    Ok(())
}

#[test]
fn removing_the_last_marker_of_an_instant_leaves_no_trace() -> TestResult {
    let mut ids = IdGen::new();
    let mut markers = Markers::new();
    let only = marker(&mut ids, (1, 1), "only")?;
    let id = only.id;
    markers.insert(only)?;
    assert!(markers.remove(id).is_some());
    assert_eq!(markers, Markers::new());
    Ok(())
}

#[test]
fn insert_refuses_a_duplicate_id() -> TestResult {
    let mut ids = IdGen::new();
    let mut markers = Markers::new();
    let first = marker(&mut ids, (1, 1), "first")?;
    let id = first.id;
    let same_id = Marker {
        at: Timecode::new(2, 1)?,
        label: "elsewhere".to_owned(),
        ..first.clone()
    };
    markers.insert(first)?;
    let refused = markers.insert(same_id);
    assert_eq!(refused, Err(Error::DuplicateMarker { id }));
    assert_eq!(
        refused.map_err(|error| error.to_string()),
        Err("marqueur MarkerId(0) déjà présent".to_owned())
    );
    assert_eq!(labels(&markers), ["first"], "le refus ne change rien");
    Ok(())
}

#[test]
fn check_invariants_detects_a_duplicate_written_behind_its_back() -> TestResult {
    let mut ids = IdGen::new();
    let mut markers = Markers::new();
    let first = marker(&mut ids, (1, 1), "first")?;
    let mut twin = first.clone();
    twin.at = Timecode::new(2, 1)?;
    markers.insert(first.clone())?;
    markers.check_invariants()?;
    markers.by_position.entry(twin.at).or_default().push(twin);
    let error = markers.check_invariants();
    assert_eq!(error, Err(Error::DuplicateMarker { id: first.id }));
    Ok(())
}

// Une base ≤ 2^16 et un numérateur dans i32 par marqueur : rien ne déborde,
// donc chaque échec est une faute de logique.
fn any_positions() -> impl Strategy<Value = Vec<(i32, u32)>> {
    prop::collection::vec((any::<i32>(), 1..=u32::from(u16::MAX)), 0..64)
}

fn filled(positions: &[(i32, u32)]) -> Result<Markers, Error> {
    let mut ids = IdGen::new();
    let mut markers = Markers::new();
    for &(num, den) in positions {
        markers.insert(marker(&mut ids, (i64::from(num), den), "")?)?;
    }
    Ok(markers)
}

proptest! {
    #[test]
    fn any_insertion_order_iterates_sorted_and_complete(positions in any_positions()) {
        let markers = filled(&positions)?;
        let seen: Vec<Timecode> = markers.iter().map(|marker| marker.at).collect();
        prop_assert_eq!(seen.len(), positions.len());
        prop_assert!(seen.is_sorted());
    }

    #[test]
    fn every_marker_comes_out_by_its_own_id(positions in any_positions()) {
        let mut markers = filled(&positions)?;
        let ids: Vec<MarkerId> = markers.iter().map(|marker| marker.id).collect();
        for id in ids.iter().rev() {
            let removed = markers.remove(*id);
            prop_assert_eq!(removed.map(|marker| marker.id), Some(*id));
        }
        prop_assert_eq!(markers, Markers::new());
    }
}
