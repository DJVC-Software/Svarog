use std::error::Error as StdError;

use proptest::prelude::*;
use proptest::test_runner::TestCaseError;

use crate::error::Operation;
use crate::ids::IdGen;
use crate::ratio::Ratio;

use super::*;

type TestResult = Result<(), Box<dyn StdError>>;

/// Clip de `seconds` s de source depuis zéro, posé à `position`, à la
/// vitesse `speed`.
fn clip(seconds: i64, position: Timecode, speed: (i64, u32)) -> Result<Clip, Error> {
    let mut ids = IdGen::new();
    Ok(Clip {
        id: ids.fresh()?,
        media: ids.fresh()?,
        source: TimeRange::new(Timecode::new(0, 1)?, Timecode::new(seconds, 1)?)?,
        position,
        speed: Ratio::new(speed.0, speed.1)?,
        enabled: true,
        volume: crate::Volume::UNITY,
        fade_in: crate::Timecode::ZERO,
        fade_out: crate::Timecode::ZERO,
        pan: crate::Pan::CENTER,
        effects: crate::ClipEffects::NEUTRAL,
        transform: crate::Transform::IDENTITY,
        color: crate::ColorGrade::NEUTRAL,
        motion: crate::Motion::STILL,
        video_effects: crate::VideoEffects::NEUTRAL,
        reverse: false,
        freeze: false,
        extension_effects: Vec::new(),
        stabilization: crate::Stabilization::OFF,
    })
}

#[test]
fn a_clip_split_inside_cuts_the_source_at_the_track_offset_times_the_speed() -> TestResult {
    // Vitesse, instant de coupe sur la piste, instant de coupe dans la
    // source : quatre secondes de source posées à 1 s.
    let cases = [
        ((1, 1), (5, 2), (3, 2)),
        ((2, 1), (3, 2), (1, 1)),
        ((24_000, 1_001), (48_000 + 1_001, 48_000), (1, 2)),
        ((24_000, 1_001), (48_000 + 7, 48_000), (1, 286)),
    ];
    for (speed, at, cut) in cases {
        let whole = clip(4, Timecode::new(1, 1)?, speed)?;
        let at = Timecode::new(at.0, at.1)?;
        let (left, right) = whole.split_at(at)?.ok_or("à l'intérieur du clip")?;
        assert_eq!(left.source.end(), Timecode::new(cut.0, cut.1)?, "{speed:?}");
        assert_eq!(
            left.source.union_if_adjacent(&right.source)?,
            Some(whole.source)
        );
        let (played_left, played_right) = (left.timeline_range()?, right.timeline_range()?);
        assert_eq!((played_left.end(), right.position), (at, at));
        assert_eq!(
            played_left.union_if_adjacent(&played_right)?,
            Some(whole.timeline_range()?)
        );
        let alike = |half: Clip| (half.id, half.media, half.speed, half.enabled);
        assert_eq!([alike(left), alike(right)], [alike(whole); 2]);
    }
    Ok(())
}

#[test]
fn a_clip_split_on_a_bound_or_outside_is_no_split() -> TestResult {
    let whole = clip(2, Timecode::new(1, 1)?, (1, 1))?;
    for (num, den) in [(0, 1), (1, 1), (3, 1), (7, 2)] {
        assert_eq!(
            whole.split_at(Timecode::new(num, den)?)?,
            None,
            "{num}/{den}"
        );
    }
    let mut frozen = whole;
    frozen.speed = Ratio::new(0, 1)?;
    assert_eq!(frozen.split_at(Timecode::new(2, 1)?), Err(Error::ZeroSpeed));
    Ok(())
}

fn range(start: (i64, u32), duration: (i64, u32)) -> Result<TimeRange, Error> {
    TimeRange::new(
        Timecode::new(start.0, start.1)?,
        Timecode::new(duration.0, duration.1)?,
    )
}

#[test]
fn split_at_the_start_or_the_end_is_no_split() -> TestResult {
    let whole = range((1, 2), (1, 1))?;
    assert_eq!(whole.split_at(whole.start())?, None);
    assert_eq!(whole.split_at(whole.end())?, None);
    assert_eq!(whole.split_at(Timecode::new(0, 1)?)?, None);
    assert_eq!(whole.split_at(Timecode::new(2, 1)?)?, None);
    Ok(())
}

#[test]
fn split_inside_keeps_both_halves_adjacent() -> TestResult {
    let whole = range((0, 1), (1, 1))?;
    let (left, right) = whole
        .split_at(Timecode::new(1, 3)?)?
        .ok_or("1/3 est à l'intérieur de [0, 1)")?;
    assert_eq!(left, range((0, 1), (1, 3))?);
    assert_eq!(right, range((1, 3), (2, 3))?);
    assert_eq!(left.end(), right.start());
    assert!(!left.overlaps(&right));
    Ok(())
}

#[test]
fn a_half_whose_duration_leaves_the_type_is_an_overflow() -> TestResult {
    // 2^16 et 2^16 + 1 sont premiers entre eux : la moitié droite,
    // 1/65536 - 1/65537, a un dénominateur qui dépasse u32.
    let whole = range((0, 1), (1, 65_536))?;
    let at = Timecode::new(1, 65_537)?;
    assert_eq!(
        whole.split_at(at),
        Err(Error::Overflow {
            operation: Operation::Sub(whole.end(), at),
        })
    );
    Ok(())
}

#[test]
fn adjacent_ranges_join_in_either_order() -> TestResult {
    let first = range((0, 1), (1, 30))?;
    let second = range((1, 30), (1, 48_000))?;
    let whole = range((0, 1), (1_601, 48_000))?;
    assert_eq!(first.union_if_adjacent(&second)?, Some(whole));
    assert_eq!(second.union_if_adjacent(&first)?, Some(whole));
    Ok(())
}

#[test]
fn overlapping_or_separated_ranges_do_not_join() -> TestResult {
    let first = range((0, 1), (1, 1))?;
    let overlapping = range((1, 2), (1, 1))?;
    let separated = range((2, 1), (1, 1))?;
    assert_eq!(first.union_if_adjacent(&overlapping)?, None);
    assert_eq!(first.union_if_adjacent(&separated)?, None);
    assert_eq!(first.union_if_adjacent(&first)?, None);
    Ok(())
}

#[test]
fn a_union_whose_duration_leaves_the_type_is_an_overflow() -> TestResult {
    // Chaque intervalle tient : ses bornes se compensent. Leur union,
    // [-1/65536, 1/65537), a une durée dont le dénominateur dépasse u32.
    let first = range((-1, 65_536), (1, 65_536))?;
    let second = range((0, 1), (1, 65_537))?;
    assert_eq!(
        first.union_if_adjacent(&second),
        Err(Error::Overflow {
            operation: Operation::Add(first.duration(), second.duration()),
        })
    );
    Ok(())
}

// Une seule base ≤ 2^16, numérateurs dans i32 : aucune somme ni différence
// ne déborde, donc chaque échec est une faute de logique. L'instant de
// coupe est tiré strictement entre les deux bornes, d'où une durée ≥ 2.
fn range_and_inner_instant() -> impl Strategy<Value = (TimeRange, Timecode)> {
    (1..=u32::from(u16::MAX), any::<i32>(), 2..=i32::MAX)
        .prop_flat_map(|(den, start, duration)| (Just((den, start, duration)), 1..duration))
        .prop_filter_map(
            "intervalle hors bornes",
            |((den, start, duration), offset)| {
                let start = Timecode::new(i64::from(start), den).ok()?;
                let duration = Timecode::new(i64::from(duration), den).ok()?;
                let at = start
                    .checked_add(Timecode::new(i64::from(offset), den).ok()?)
                    .ok()?;
                Some((TimeRange::new(start, duration).ok()?, at))
            },
        )
}

proptest! {
    #[test]
    fn split_halves_are_adjacent_and_rejoin_into_the_whole(
        (whole, at) in range_and_inner_instant()
    ) {
        let Some((left, right)) = whole.split_at(at)? else {
            return Err(TestCaseError::fail("l'instant de coupe est à l'intérieur"));
        };
        prop_assert!(left.start() < left.end());
        prop_assert!(right.start() < right.end());
        prop_assert_eq!(left.end(), right.start());
        prop_assert_eq!(left.end(), at);
        prop_assert!(!left.overlaps(&right));
        prop_assert_eq!(left.intersection(&right)?, None);
        prop_assert_eq!(left.union_if_adjacent(&right)?, Some(whole));
        prop_assert_eq!(right.union_if_adjacent(&left)?, Some(whole));
    }
}
