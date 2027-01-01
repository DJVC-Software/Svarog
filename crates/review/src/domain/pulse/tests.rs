//! Les temps forts portés sur la piste (SV-432).

use std::error::Error as StdError;

use svarog_timeline::{Ratio, TimeRange, Timecode};

use super::bars_on;
use crate::domain::{Block, ItemId};

type TestResult = Result<(), Box<dyn StdError>>;

fn at(num: i64, den: u32) -> Result<Timecode, Box<dyn StdError>> {
    Ok(Timecode::new(num, den)?)
}

/// Un clip posé à 10 s pour quatre secondes de piste, qui lit sa source
/// depuis 2 s à la vitesse `speed`.
fn music(speed: Option<Ratio>) -> Result<Block, Box<dyn StdError>> {
    let length = at(4, 1)?;
    let read = match speed {
        Some(speed) => length.checked_mul_ratio(speed)?,
        None => length,
    };
    Ok(Block {
        id: ItemId("1".to_owned()),
        span: TimeRange::new(at(10, 1)?, length)?,
        label: "musique.wav".to_owned(),
        link: None,
        source: Some(TimeRange::new(at(2, 1)?, read)?),
        speed,
        sound: None,
        media: Some("1".to_owned()),
        transform: None,
        color: None,
        title: None,
        motion: None,
        video_effects: None,
        reverse: false,
        freeze: false,
        extension_effects: Vec::new(),
        stabilization: svarog_timeline::Stabilization::OFF,
        enabled: true,
    })
}

#[test]
fn the_bars_the_clip_plays_fall_after_its_position() -> TestResult {
    let bars = [at(1, 1)?, at(9, 4)?, at(17, 4)?, at(25, 4)?];
    // 1 s est avant la source, 25/4 s après sa fin (6 s).
    assert_eq!(bars_on(&music(None)?, &bars), vec![at(41, 4)?, at(49, 4)?]);
    Ok(())
}

#[test]
fn a_clip_played_twice_as_fast_brings_its_bars_twice_as_close() -> TestResult {
    let bars = [at(2, 1)?, at(4, 1)?, at(6, 1)?, at(8, 1)?];
    let fast = music(Some(Ratio::new(2, 1)?))?;
    assert_eq!(
        bars_on(&fast, &bars),
        vec![at(10, 1)?, at(11, 1)?, at(12, 1)?, at(13, 1)?]
    );
    Ok(())
}
