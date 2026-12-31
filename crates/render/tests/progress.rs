//! Le parseur de progression sur une capture réelle de `-progress`
//! (docs/INGENIERIE.md § 3.5), découpée en morceaux arbitraires : la même
//! suite de blocs quel que soit le découpage.
//!
//! `fixtures/progress.txt` est la sortie, telle quelle, de ffmpeg 9.0.1 :
//!
//! ```text
//! ffmpeg -hide_banner -nostats -re -f lavfi -i testsrc=duration=2:rate=25 \
//!     -f lavfi -i sine=duration=2 -stats_period 0.25 -progress pipe:1 -f null -
//! ```
//!
//! `-re` lit les sources au rythme réel, pour que deux secondes donnent
//! plusieurs blocs, et `-stats_period` en demande un tous les quarts de
//! seconde. Les valeurs attendues sont transcrites de la capture à la
//! main, pas lues par le parseur.

use std::error::Error as StdError;

use proptest::prelude::*;
use svarog_render::{Percent, Progress, ProgressParser};
use svarog_timeline::{Ratio, Timecode};

type TestResult = Result<(), Box<dyn StdError>>;

const CAPTURE: &[u8] = include_bytes!("fixtures/progress.txt");

/// Les six blocs de la capture : trames, cadence en centièmes, instant en
/// microsecondes, avancement sur les deux secondes de `testsrc`, vitesse
/// en centièmes.
const BLOCKS: [(u64, Option<i64>, i64, u8, i64); 6] = [
    (19, None, 928_798, 46, 350),
    (26, None, 1_207_438, 60, 228),
    (32, None, 1_462_857, 73, 184),
    (39, Some(3_676), 1_718_277, 85, 162),
    (46, Some(3_468), 1_950_476, 97, 147),
    (50, Some(3_401), 2_000_000, 100, 136),
];

fn transcribed() -> Result<Vec<Progress>, Box<dyn StdError>> {
    BLOCKS
        .iter()
        .map(|&(frame, fps, out_time_us, percent, speed)| {
            Ok(Progress {
                frame,
                fps: fps.map(|fps| Ratio::new(fps, 100)).transpose()?,
                out_time: Timecode::new(out_time_us, 1_000_000)?,
                percent: Some(Percent::new(percent)?),
                speed: Some(Ratio::new(speed, 100)?),
            })
        })
        .collect()
}

/// Ce qu'une lecture de la capture donne.
#[derive(Debug, PartialEq, Eq)]
struct Reading {
    blocks: Vec<Progress>,
    /// `finished()` avant le dernier morceau : ne doit jamais l'être.
    finished_early: bool,
    /// `finished()` après le dernier.
    finished: bool,
}

/// La capture lue morceau par morceau, coupée à chaque point de `cuts`,
/// croissants et dans `[1, len)` ; sans coupe, d'un seul morceau.
fn read_in_pieces(
    cuts: impl IntoIterator<Item = usize>,
) -> Result<Reading, svarog_timeline::Error> {
    let mut parser = ProgressParser::new(Some(Timecode::new(2, 1)?));
    let mut blocks = Vec::new();
    let mut finished_early = false;
    let mut start = 0;
    for cut in cuts.into_iter().chain([CAPTURE.len()]) {
        finished_early |= parser.finished();
        blocks.extend(parser.feed(&CAPTURE[start..cut]));
        start = cut;
    }
    Ok(Reading {
        blocks,
        finished_early,
        finished: parser.finished(),
    })
}

#[test]
fn the_capture_read_whole_gives_the_six_transcribed_blocks() -> TestResult {
    let reading = read_in_pieces([])?;
    assert_eq!(reading.blocks, transcribed()?);
    assert!(reading.finished, "`progress=end` clôt la capture");
    assert!(!reading.finished_early);
    Ok(())
}

#[test]
fn every_chunk_size_gives_the_same_sequence() -> TestResult {
    let whole = read_in_pieces([])?;
    for size in 1..=CAPTURE.len() {
        let cuts = (size..CAPTURE.len()).step_by(size);
        assert_eq!(read_in_pieces(cuts)?, whole, "morceaux de {size} octets");
    }
    Ok(())
}

proptest! {
    #[test]
    fn any_cut_points_give_the_same_sequence(
        cuts in prop::collection::btree_set(1..CAPTURE.len(), 0..64)
    ) {
        prop_assert_eq!(read_in_pieces(cuts)?, read_in_pieces([])?);
    }
}
