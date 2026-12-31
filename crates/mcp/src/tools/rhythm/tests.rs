//! Le choix du repère, sans projet ni analyse : les repères sont écrits à
//! la main, comme l'analyse de clics à 120 BPM les rendrait.

use std::error::Error as StdError;

use svarog_timeline::{FrameRate, Timecode};

use super::{Mark, held};

type TestResult = Result<(), Box<dyn StdError>>;

/// Un temps toutes les demi-secondes, tenu à un quart de seconde, chacun
/// une milliseconde après sa trame, comme l'analyse les rend.
fn beats() -> Result<Vec<Mark>, Box<dyn StdError>> {
    (0..8)
        .map(|k| {
            Ok(Mark {
                at: Timecode::new(500 * k + 1, 1_000)?,
                reach: Timecode::new(1, 4)?,
            })
        })
        .collect()
}

#[test]
fn a_mark_off_the_frame_grid_lands_on_the_nearest_frame() -> TestResult {
    let (at, missed) = held(&beats()?, Timecode::new(193, 100)?, FrameRate::FPS_25)?;
    assert_eq!(at, Timecode::new(2, 1)?);
    assert!(missed.is_none());
    Ok(())
}

#[test]
fn a_position_past_half_a_period_stays_and_names_the_nearest_mark() -> TestResult {
    let raw = Timecode::new(5, 1)?;
    let (at, missed) = held(&beats()?, raw, FrameRate::FPS_25)?;
    assert_eq!(at, raw);
    // 3,501 s fait 87,525 trames à 25 i/s : la plus proche est la 88e.
    let nearest = Timecode::new(88, 25)?;
    assert_eq!(missed, Some((Some(nearest), Timecode::new(1, 4)?)));
    Ok(())
}
