//! Les cases de la bande d'un clip (SV-395).

use std::error::Error as StdError;

use svarog_timeline::{Ratio, TimeRange, Timecode};

use super::{Filming, cells};
use crate::domain::{Block, Extent, ItemId, Viewport, ZoomStep};

type TestResult = Result<(), Box<dyn StdError>>;

fn seconds(num: i64, den: u32) -> Result<Timecode, Box<dyn StdError>> {
    Ok(Timecode::new(num, den)?)
}

fn range(start: Timecode, duration: Timecode) -> Result<TimeRange, Box<dyn StdError>> {
    Ok(TimeRange::new(start, duration)?)
}

/// Un clip de dix secondes posé à zéro, qui lit sa source de `from` à la
/// vitesse `speed`.
fn clip(from: Timecode, speed: Ratio) -> Result<Block, Box<dyn StdError>> {
    let ten = seconds(10, 1)?;
    Ok(Block {
        id: ItemId("1".to_owned()),
        span: range(Timecode::ZERO, ten)?,
        label: "plan.mp4".to_owned(),
        link: None,
        source: Some(range(from, ten.checked_mul_ratio(speed)?)?),
        speed: Some(speed),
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

/// La vue par défaut, 40 pixels par seconde, zoomée `steps` fois, et des
/// cases de 80 pixels sur les 100 premières secondes.
fn filming(steps: usize) -> Result<Filming, Box<dyn StdError>> {
    let extent = Extent {
        start: Timecode::ZERO,
        end: seconds(100, 1)?,
    };
    let view = (0..steps).fold(Viewport::default(), |view, _| {
        view.zoomed(ZoomStep::In, 0, extent)
    });
    Ok(Filming {
        view,
        cell: 80,
        visible: range(Timecode::ZERO, seconds(100, 1)?)?,
    })
}

fn instants(block: &Block, filming: &Filming) -> Vec<Timecode> {
    cells(block, filming).iter().map(|cell| cell.at).collect()
}

/// À 40 pixels par seconde, une case de 80 pixels couvre deux secondes.
#[test]
fn a_cell_shows_the_source_at_its_left_edge() -> TestResult {
    let block = clip(Timecode::ZERO, Ratio::default())?;
    let expected: Vec<Timecode> = (0..5)
        .map(|nth| seconds(2 * nth, 1))
        .collect::<Result<_, _>>()?;
    assert_eq!(instants(&block, &filming(0)?), expected);
    Ok(())
}

#[test]
fn a_zoom_in_keeps_every_instant_already_shown() -> TestResult {
    let block = clip(Timecode::ZERO, Ratio::default())?;
    let coarse = instants(&block, &filming(0)?);
    let fine = instants(&block, &filming(1)?);
    assert_eq!(fine.len(), 10, "{fine:?}");
    assert!(
        coarse.iter().all(|at| fine.contains(at)),
        "{coarse:?} ⊄ {fine:?}"
    );
    Ok(())
}

/// Un clip rapide lit plus de source par case : le pas de la grille suit.
#[test]
fn a_faster_clip_steps_further_in_its_source() -> TestResult {
    let block = clip(Timecode::ZERO, Ratio::new(2, 1)?)?;
    let shown = instants(&block, &filming(0)?);
    assert_eq!(shown.get(1), Some(&seconds(4, 1)?), "{shown:?}");
    Ok(())
}

/// Une source qui commence entre deux points de la grille : la première
/// case montre son début, jamais ce qui le précède.
#[test]
fn no_cell_shows_the_source_before_the_clip_plays_it() -> TestResult {
    let block = clip(seconds(1, 3)?, Ratio::default())?;
    let shown = instants(&block, &filming(0)?);
    assert_eq!(shown.first(), Some(&seconds(1, 3)?), "{shown:?}");
    assert!(
        shown
            .iter()
            .all(|at| *at >= seconds(1, 3).unwrap_or(Timecode::ZERO))
    );
    Ok(())
}

/// La vue commence à cinq secondes : la première case calculée est celle
/// qui la couvre, de quatre à six.
#[test]
fn only_the_cells_the_view_shows_are_computed() -> TestResult {
    let block = clip(Timecode::ZERO, Ratio::default())?;
    let filming = Filming {
        visible: range(seconds(5, 1)?, seconds(2, 1)?)?,
        ..filming(0)?
    };
    let shown = cells(&block, &filming);
    let spans: Vec<Timecode> = shown.iter().map(|cell| cell.span.start()).collect();
    assert_eq!(spans, [seconds(4, 1)?, seconds(6, 1)?]);
    Ok(())
}

#[test]
fn a_layer_has_no_cell() -> TestResult {
    let block = Block {
        source: None,
        speed: None,
        ..clip(Timecode::ZERO, Ratio::default())?
    };
    assert!(cells(&block, &filming(0)?).is_empty());
    Ok(())
}
