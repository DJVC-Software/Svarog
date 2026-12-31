//! Le temps OTIO relu, sur des textes forgés à la main : les deux formes de ses
//! nombres, les quatre cadences NTSC, les trois refus, et la propriété de
//! l'aller-retour avec l'écriture.

use std::error::Error as StdError;

use proptest::prelude::*;
use svarog_timeline::{Error as TimelineError, FrameRate};

use super::*;
use crate::otio::time::RationalTime as Written;

type TestResult = Result<(), Box<dyn StdError>>;

/// L'endroit du document que ces épreuves donnent : les refus le recopient,
/// chacun avec le nom du champ qu'il a lu.
const AT: &str = "tracks.children[0].children[1].source_range";

/// Un `RationalTime.1` tel qu'un fichier l'écrit, `OTIO_SCHEMA`
/// compris : le champ que ces structures ne lisent pas est là dans
/// chaque épreuve, et un `deny_unknown_fields` les ferait toutes tomber.
fn rational_time(rate: &str, value: &str) -> String {
    format!(r#"{{"OTIO_SCHEMA":"RationalTime.1","rate":{rate},"value":{value}}}"#)
}

fn time_range(start: &str, duration: &str) -> String {
    format!(r#"{{"OTIO_SCHEMA":"TimeRange.1","start_time":{start},"duration":{duration}}}"#)
}

/// L'instant qu'écrit ce texte.
fn read(rate: &str, value: &str) -> Result<Timecode, Box<dyn StdError>> {
    Ok(serde_json::from_str::<RationalTime>(&rational_time(rate, value))?.seconds(AT)?)
}

/// Le refus, pour les textes qui n'en portent pas un.
fn refused(rate: &str, value: &str) -> Result<Error, Box<dyn StdError>> {
    match serde_json::from_str::<RationalTime>(&rational_time(rate, value))?.seconds(AT) {
        Ok(time) => Err(format!("{time:?} accepté").into()),
        Err(error) => Ok(error),
    }
}

/// Deux secondes à 25 i/s, écrites en entiers par notre export et en
/// flottants par la bibliothèque de référence : un seul instant. Un
/// `rate: u32` typé refuse la seconde écriture.
#[test]
fn an_integer_and_the_double_that_equals_it_give_the_same_instant() -> TestResult {
    assert_eq!(read("25", "50")?, Timecode::new(2, 1)?);
    assert_eq!(read("25.0", "50.0")?, Timecode::new(2, 1)?);
    // Hors de la grille des trames, un échantillon à 48 kHz.
    assert_eq!(read("48000", "1")?, Timecode::new(1, 48_000)?);
    Ok(())
}

/// La trame 1 à chacune des quatre cadences NTSC : `1001/n` seconde,
/// recopié à la main — une trame dure `1 ÷ (n/1001)` seconde. Diviser
/// par la cadence et non multiplier par elle est tout l'écart entre ces
/// nombres et `n/1001` s.
#[test]
fn the_first_frame_at_an_ntsc_rate_lasts_1001_over_n() -> TestResult {
    assert_eq!(
        read("23.976023976023978", "1.0")?,
        Timecode::new(1_001, 24_000)?
    );
    assert_eq!(
        read("29.97002997002997", "1.0")?,
        Timecode::new(1_001, 30_000)?
    );
    assert_eq!(
        read("59.94005994005994", "1.0")?,
        Timecode::new(1_001, 60_000)?
    );
    assert_eq!(
        read("47.952047952047955", "1.0")?,
        Timecode::new(1_001, 48_000)?
    );
    Ok(())
}

/// Une cadence que personne n'écrit est refusée plutôt qu'arrondie :
/// `0.8545454551724138` n'est aucune fraction de dénominateur ≤ 1001.
#[test]
fn a_rate_that_is_no_exact_fraction_is_refused() -> TestResult {
    let error = refused("0.8545454551724138", "1")?;
    assert!(matches!(error, Error::OtioInexactTime { .. }), "{error:?}");
    // L'endroit nomme le champ, `rate`, et pas seulement l'instant : les
    // deux nombres d'un `RationalTime.1` se corrigent séparément.
    assert_eq!(
        error.to_string(),
        concat!(
            "import OTIO : tracks.children[0].children[1].source_range.rate : ",
            "0.8545454551724138 n'est pas un temps rationnel exact"
        )
    );
    Ok(())
}

/// Une cadence nulle n'est pas un temps : la division la refuse, sous ses deux
/// écritures — l'entier du nôtre et le flottant du tiers.
///
/// Le message nomme l'endroit du document, recopié à la main : sans lui,
/// « vitesse nulle » ne dit pas lequel des cinquante clips corriger.
#[test]
fn a_rate_of_zero_is_refused() -> TestResult {
    for rate in ["0", "0.0"] {
        let zero = refused(rate, "50")?;
        assert!(
            matches!(
                zero,
                Error::OtioImportTime {
                    source: TimelineError::ZeroSpeed,
                    ..
                }
            ),
            "{rate} : {zero:?}"
        );
        assert_eq!(
            zero.to_string(),
            "import OTIO : tracks.children[0].children[1].source_range : vitesse nulle",
            "{rate}"
        );
    }
    Ok(())
}

/// Une cadence négative n'en est pas une non plus, et c'est la construction du
/// rapport qui la refuse — une couche avant la division.
#[test]
fn a_rate_below_zero_is_refused() -> TestResult {
    let negative = refused("-25", "50")?;
    assert!(
        matches!(
            negative,
            Error::OtioImportTime {
                source: TimelineError::NegativeRatio { num: -25, .. },
                ..
            }
        ),
        "{negative:?}"
    );
    Ok(())
}

/// Un intervalle donne trois réponses distinctes : son début, sa durée,
/// et l'intervalle du domaine. Les échanger se voit ici — 2 s ne sont
/// pas 3 s, et la fin n'est pas la durée.
#[test]
fn a_time_range_reads_its_start_its_duration_and_its_bounds() -> TestResult {
    let json = time_range(
        &rational_time("25.0", "50.0"),
        &rational_time("25.0", "75.0"),
    );
    let range: TimeRange = serde_json::from_str(&json)?;
    assert_eq!(range.start(AT)?, Timecode::new(2, 1)?);
    assert_eq!(range.duration(AT)?, Timecode::new(3, 1)?);
    let bounds = range.bounds(AT)?;
    assert_eq!(bounds.start(), Timecode::new(2, 1)?);
    assert_eq!(bounds.duration(), Timecode::new(3, 1)?);
    assert_eq!(bounds.end(), Timecode::new(5, 1)?);
    Ok(())
}

/// Un marqueur s'écrit en intervalle de durée nulle (`otio/marker.rs`) :
/// sa durée se lit, et le domaine refuse d'en faire un intervalle. Une
/// lecture qui passerait tout par `bounds` perdrait tous les marqueurs.
#[test]
fn an_instant_has_a_zero_duration_and_no_bounds() -> TestResult {
    let json = time_range(&rational_time("25", "50"), &rational_time("25", "0"));
    let range: TimeRange = serde_json::from_str(&json)?;
    assert_eq!(range.start(AT)?, Timecode::new(2, 1)?);
    assert_eq!(range.duration(AT)?, Timecode::new(0, 1)?);
    let refused = range.bounds(AT).err();
    assert!(
        matches!(
            refused,
            Some(Error::OtioImportTime {
                source: TimelineError::EmptyRange { .. },
                ..
            })
        ),
        "{refused:?}"
    );
    Ok(())
}

fn any_frame_rate() -> impl Strategy<Value = FrameRate> {
    prop_oneof![
        Just(FrameRate::FPS_24),
        Just(FrameRate::FPS_23_976),
        Just(FrameRate::FPS_25),
        Just(FrameRate::FPS_29_97),
        Just(FrameRate::FPS_60),
    ]
}

proptest! {
    // Ce que l'export écrit d'un instant se relit égal, sur n'importe
    // quel instant et n'importe quelle grille. L'attendu n'est pas tiré
    // du code sous test : c'est l'instant de départ, et l'écriture vient
    // de l'autre direction, dont l'exactitude a son propre proptest
    // (`otio/time.rs`). Les bornes sont les siennes : rien ne déborde.
    #[test]
    fn what_the_export_writes_of_an_instant_reads_back_equal(
        num in any::<i32>(),
        den in 1..=u32::from(u16::MAX),
        grid in any_frame_rate(),
    ) {
        let time = Timecode::new(i64::from(num), den)?;
        let written = serde_json::to_string(&Written::exact(time, grid)?)?;
        let read = serde_json::from_str::<RationalTime>(&written)?.seconds(AT)?;
        prop_assert_eq!(read, time);
    }
}
