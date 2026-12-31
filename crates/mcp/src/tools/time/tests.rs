//! Les deux écritures admises d'un temps, et tout ce qui n'en est pas.

use crate::testing::TestResult;

use super::*;

/// Le temps qu'écrit `text`, lu comme un paramètre d'outil.
fn read_time(text: &str) -> Result<Timecode, ToolError> {
    read(text, "at")
}

#[test]
fn a_rational_is_read_in_the_base_the_domain_wrote_it_in() -> TestResult {
    assert_eq!(read_time("5/2")?, Timecode::new(5, 2)?);
    assert_eq!(read_time("-1/25")?, Timecode::new(-1, 25)?);
    assert_eq!(read_time("0/1")?, Timecode::new(0, 1)?);
    Ok(())
}

/// L'horloge vaut le rationnel exact `millièmes/1000` : jamais un flottant,
/// jamais un arrondi.
#[test]
fn a_clock_is_read_as_exact_thousandths() -> TestResult {
    assert_eq!(read_time("00:00:02.500")?, Timecode::new(2_500, 1_000)?);
    assert_eq!(read_time("01:01:01.500")?, Timecode::new(7_323, 2)?);
    assert_eq!(read_time("-00:00:00.333")?, Timecode::new(-333, 1_000)?);
    // Les heures grandissent au-delà de deux chiffres, comme `Display`.
    assert_eq!(read_time("100:00:00.000")?, Timecode::new(360_000, 1)?);
    Ok(())
}

/// Ce que `Display` écrit se relit tel quel : l'agent recopie un
/// `_display` d'une réponse dans un paramètre sans le traduire.
#[test]
fn what_display_writes_reads_back_to_the_same_instant() -> TestResult {
    for (num, den) in [(0, 1), (2_500, 1_000), (7_323, 2), (-333, 1_000)] {
        let time = Timecode::new(num, den)?;
        assert_eq!(read_time(&time.to_string())?, time, "{time}");
    }
    Ok(())
}

/// Des secondes décimales valent le rationnel exact qu'elles écrivent
/// (ADR 0020) : `1.48` n'est pas le flottant le plus proche.
#[test]
fn decimal_seconds_are_read_as_an_exact_rational() -> TestResult {
    assert_eq!(read_time("1.48")?, Timecode::new(37, 25)?);
    assert_eq!(read_time("12")?, Timecode::new(12, 1)?);
    assert_eq!(read_time("-0.5")?, Timecode::new(-1, 2)?);
    assert_eq!(read_time("0.1")?, Timecode::new(1, 10)?);
    assert_eq!(
        read_time("0.123456789")?,
        Timecode::new(123_456_789, 1_000_000_000)?
    );
    Ok(())
}

/// L'ADR 0020 refuse l'exposant, le point sans chiffre d'un côté, plus de
/// neuf décimales ; l'ADR 0007, le compteur de trames.
#[test]
fn a_frame_counter_and_a_malformed_decimal_are_refused_as_invalid_time() -> TestResult {
    let refused = [
        "00:00:02:12",
        "",
        "N/A",
        "+1/2",
        "01/2",
        "1/0",
        "1e3",
        "1.",
        ".5",
        "-",
        "+2",
        "1,5",
        " 1",
        "0.1234567890",
        "--1",
    ];
    for written in refused {
        let refusal = read_time(written).err().ok_or("refus attendu")?;
        assert_eq!(refusal.code, "invalid_time", "« {written} »");
        assert_eq!(refusal.details, Some(json!({ "parameter": "at" })));
    }
    Ok(())
}

/// Soixante minutes, soixante secondes ou un groupe mal cadré seraient une
/// seconde écriture d'un instant que `Display` écrit déjà autrement.
#[test]
fn a_clock_group_outside_its_shape_is_refused() {
    let refused = [
        "00:60:00.000",
        "00:00:60.000",
        "0:00:00.000",
        "00:0:00.000",
        "00:00:0.000",
        "00:00:00.00",
        "00:00:00.0000",
        "00:00:00,000",
        "00:00:00",
        "-00:00:-1.000",
    ];
    for written in refused {
        assert!(read_time(written).is_err(), "« {written} » admis");
    }
}

#[test]
fn a_time_is_written_once_as_a_fraction_and_once_as_a_clock() -> TestResult {
    let mut fields = Map::new();
    write(&mut fields, "position", Timecode::new(5, 2)?);
    assert_eq!(fields["position"], json!("5/2"));
    assert_eq!(fields["position_display"], json!("00:00:02.500"));
    Ok(())
}

/// Un intervalle rend la borne que le domaine calcule : l'agent n'a pas à
/// l'additionner lui-même, et ne peut pas se tromper de base.
#[test]
fn an_interval_carries_its_two_bounds_and_the_computed_end() -> TestResult {
    let range = TimeRange::new(Timecode::new(2, 1)?, Timecode::new(1, 2)?)?;
    let rendered = interval(range);
    assert_eq!(rendered["start"], json!("2/1"));
    assert_eq!(rendered["duration"], json!("1/2"));
    assert_eq!(rendered["end"], json!("5/2"));
    assert_eq!(rendered["end_display"], json!("00:00:02.500"));
    Ok(())
}

#[test]
fn a_compact_time_is_written_in_exact_decimal_seconds_or_as_a_fraction() -> TestResult {
    let written = |num, den| Timecode::new(num, den).map(super::compact);
    assert_eq!(written(53, 25)?, json!("2.12"));
    assert_eq!(written(2, 1)?, json!("2"));
    assert_eq!(written(-1, 2)?, json!("-0.5"));
    assert_eq!(written(1, 3)?, json!("1/3"));
    for (num, den) in [(53, 25), (-1, 2), (1, 3), (1_001, 30_000)] {
        let text = written(num, den)?;
        let read = super::read(text.as_str().ok_or("texte")?, "t")?;
        assert_eq!(read, Timecode::new(num, den)?);
    }
    Ok(())
}
