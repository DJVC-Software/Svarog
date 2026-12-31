//! Ce qu'une chaîne doit être pour nommer une entité.

use std::error::Error as StdError;

use serde_json::{Value, json};
use svarog_timeline::{ClipId, TrackId};

use super::read;

type TestResult = Result<(), Box<dyn StdError>>;

/// Le code du refus que `text` provoque, et ce que le refus nomme.
fn refusal(text: &str) -> Result<(&'static str, Option<Value>), Box<dyn StdError>> {
    match read::<TrackId>(text, "track_id") {
        Ok(_) => Err(format!("« {text} » accepté").into()),
        Err(refused) => Ok((refused.code, refused.details)),
    }
}

#[test]
fn a_decimal_string_names_an_entity_of_any_family() -> TestResult {
    let track: TrackId = read("12", "track_id")?;
    assert_eq!(serde_json::to_value(track)?, json!(12));
    let clip: ClipId = read("0", "clip_id")?;
    assert_eq!(serde_json::to_value(clip)?, json!(0));
    Ok(())
}

#[test]
fn the_other_writings_of_one_value_are_refused_with_the_parameter() -> TestResult {
    for text in ["+12", "012", " 12", "12 ", "-1", "1.0", "", "douze", "0x0c"] {
        let (code, details) = refusal(text)?;
        assert_eq!(code, "invalid_id", "« {text} » mal refusé");
        assert_eq!(
            details,
            Some(json!({ "parameter": "track_id" })),
            "« {text} »"
        );
    }
    Ok(())
}

#[test]
fn an_identifier_beyond_the_range_of_the_domain_is_refused_and_not_wrapped() -> TestResult {
    let beyond = u128::from(u64::MAX) + 1;
    assert_eq!(refusal(&beyond.to_string())?.0, "invalid_id");
    Ok(())
}
