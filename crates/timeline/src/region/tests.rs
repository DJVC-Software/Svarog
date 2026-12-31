//! L'ordre par instant de début quel que soit l'ordre d'insertion, le retrait
//! par identifiant, le refus d'un doublon et sa détection après coup.

use proptest::prelude::*;

use crate::ids::IdGen;

use super::*;

type TestResult = Result<(), Error>;

fn region(ids: &mut IdGen, at: (i64, u32), label: &str) -> Result<Region, Error> {
    Ok(Region {
        id: ids.fresh()?,
        range: TimeRange::new(Timecode::new(at.0, at.1)?, Timecode::new(1, 1)?)?,
        label: label.to_owned(),
        kind: RegionKind::Review,
    })
}

fn labels(regions: &Regions) -> Vec<&str> {
    regions.iter().map(|region| region.label.as_str()).collect()
}

#[test]
fn iteration_is_by_start_whatever_the_insertion_order() -> TestResult {
    let mut ids = IdGen::new();
    let mut regions = Regions::new();
    regions.insert(region(&mut ids, (3, 1), "third")?)?;
    regions.insert(region(&mut ids, (1, 2), "first")?)?;
    regions.insert(region(&mut ids, (1, 1), "second")?)?;
    assert_eq!(labels(&regions), ["first", "second", "third"]);
    let mut seen = Vec::new();
    for region in &regions {
        seen.push(region.label.as_str());
    }
    assert_eq!(seen, labels(&regions), "une boucle voit le même ordre");
    Ok(())
}

#[test]
fn two_regions_starting_together_are_both_kept_in_insertion_order() -> TestResult {
    let mut ids = IdGen::new();
    let mut regions = Regions::new();
    regions.insert(region(&mut ids, (1, 1), "later")?)?;
    regions.insert(region(&mut ids, (1, 2), "earlier")?)?;
    // 2/4 est le même instant que 1/2 : même groupe, après le premier.
    regions.insert(region(&mut ids, (2, 4), "earlier again")?)?;
    assert_eq!(labels(&regions), ["earlier", "earlier again", "later"]);
    regions.check_invariants()
}

#[test]
fn remove_by_id_gives_the_region_back_and_keeps_the_others() -> TestResult {
    let mut ids = IdGen::new();
    let mut regions = Regions::new();
    let doomed = region(&mut ids, (1, 2), "doomed")?;
    regions.insert(region(&mut ids, (1, 2), "twin")?)?;
    regions.insert(doomed.clone())?;
    regions.insert(region(&mut ids, (2, 1), "later")?)?;
    assert_eq!(regions.remove(doomed.id), Some(doomed.clone()));
    assert_eq!(labels(&regions), ["twin", "later"]);
    assert_eq!(
        regions.remove(doomed.id),
        None,
        "un retrait ne se rejoue pas"
    );
    let only = region(&mut ids, (5, 1), "only")?;
    let id = only.id;
    regions.insert(only)?;
    assert!(regions.remove(id).is_some());
    assert_eq!(
        regions.by_start.len(),
        2,
        "un instant vidé ne laisse aucune trace"
    );
    Ok(())
}

#[test]
fn insert_refuses_a_duplicate_id() -> TestResult {
    let mut ids = IdGen::new();
    let mut regions = Regions::new();
    let first = region(&mut ids, (1, 1), "first")?;
    let id = first.id;
    let same_id = Region {
        label: "elsewhere".to_owned(),
        kind: RegionKind::Chapter,
        ..first.clone()
    };
    regions.insert(first)?;
    let refused = regions.insert(same_id);
    assert_eq!(refused, Err(Error::DuplicateRegion { id }));
    assert_eq!(
        refused.map_err(|error| error.to_string()),
        Err("région RegionId(0) déjà présente".to_owned())
    );
    assert_eq!(labels(&regions), ["first"], "le refus ne change rien");
    Ok(())
}

#[test]
fn check_invariants_detects_a_duplicate_written_behind_its_back() -> TestResult {
    let mut ids = IdGen::new();
    let mut regions = Regions::new();
    let first = region(&mut ids, (1, 1), "first")?;
    let mut twin = first.clone();
    twin.range = TimeRange::new(Timecode::new(2, 1)?, Timecode::new(1, 1)?)?;
    regions.insert(first.clone())?;
    regions.check_invariants()?;
    regions
        .by_start
        .entry(twin.range.start())
        .or_default()
        .push(twin);
    let error = regions.check_invariants();
    assert_eq!(error, Err(Error::DuplicateRegion { id: first.id }));
    Ok(())
}

// Une base ≤ 2^16 et un numérateur dans i32 par région : rien ne déborde,
// donc chaque échec est une faute de logique.
fn any_starts() -> impl Strategy<Value = Vec<(i32, u32)>> {
    prop::collection::vec((any::<i32>(), 1..=u32::from(u16::MAX)), 0..64)
}

fn filled(starts: &[(i32, u32)]) -> Result<Regions, Error> {
    let mut ids = IdGen::new();
    let mut regions = Regions::new();
    for &(num, den) in starts {
        regions.insert(region(&mut ids, (i64::from(num), den), "")?)?;
    }
    Ok(regions)
}

proptest! {
    #[test]
    fn any_insertion_order_iterates_sorted_and_complete(starts in any_starts()) {
        let regions = filled(&starts)?;
        let seen: Vec<Timecode> = regions.iter().map(|region| region.range.start()).collect();
        prop_assert_eq!(seen.len(), starts.len());
        prop_assert!(seen.is_sorted());
        prop_assert_eq!(regions.check_invariants(), Ok(()));
    }

    #[test]
    fn every_region_comes_out_by_its_own_id(starts in any_starts()) {
        let mut regions = filled(&starts)?;
        let ids: Vec<RegionId> = regions.iter().map(|region| region.id).collect();
        for id in ids.iter().rev() {
            let removed = regions.remove(*id);
            prop_assert_eq!(removed.map(|region| region.id), Some(*id));
        }
        prop_assert_eq!(regions, Regions::new());
    }
}
