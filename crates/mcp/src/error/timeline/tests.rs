//! Chaque variante de [`Error`], sous-enums compris, passée par la table
//! (`fixtures::errors`) : un code non vide en `snake_case`, unique, le
//! message tel quel ; et les détails de quelques règles, identifiants en
//! chaîne décimale sous les noms de leurs champs.

use std::collections::BTreeSet;

use svarog_timeline::{ClipId, IdGen, LayerId, fixtures};

use super::*;
use crate::testing::is_snake_case;

type TestResult = Result<(), Error>;

/// Un exemplaire par variante, sous-enums compris, donc un code par
/// exemplaire : deux exemplaires sous le même code seraient deux
/// variantes que l'agent ne distinguerait pas.
#[test]
fn every_variant_has_its_own_snake_case_code_and_keeps_its_message() -> TestResult {
    let mut codes = BTreeSet::new();
    for error in fixtures::errors()? {
        let tool_error = ToolError::from(error.clone());
        assert!(
            is_snake_case(tool_error.code),
            "{error:?} : code « {} »",
            tool_error.code
        );
        assert_eq!(tool_error.message, error.to_string(), "{error:?}");
        assert!(
            codes.insert(tool_error.code),
            "{error:?} : code « {} » déjà pris",
            tool_error.code
        );
    }
    Ok(())
}

#[test]
fn details_name_the_identifiers_as_decimal_strings_under_the_field_names() -> TestResult {
    let mut ids = IdGen::new();
    let track: TrackId = ids.fresh()?;
    let a: ClipId = ids.fresh()?;
    let b: ClipId = ids.fresh()?;
    let details = ToolError::from(Error::Overlap { track, a, b }).details;
    assert_eq!(details, Some(json!({ "track": "0", "a": "1", "b": "2" })));
    Ok(())
}

/// Les règles d'un calque passent par un sous-enum : leurs codes et leurs
/// détails sont ceux qu'elles auraient à plat, `layer_overlap` gardant le
/// sien.
#[test]
fn layer_rules_keep_flat_codes_and_name_their_identifiers() -> TestResult {
    let mut ids = IdGen::new();
    let track: TrackId = ids.fresh()?;
    let a: LayerId = ids.fresh()?;
    let b: LayerId = ids.fresh()?;
    let overlap = ToolError::from(Error::from(LayerError::LayerOverlap { track, a, b }));
    assert_eq!(overlap.code, "layer_overlap");
    assert_eq!(
        overlap.details,
        Some(json!({ "track": "0", "a": "1", "b": "2" }))
    );
    let unknown = ToolError::from(Error::from(LayerError::UnknownLayer { layer: b }));
    assert_eq!(unknown.code, "unknown_layer");
    assert_eq!(unknown.message, "calque LayerId(2) inconnu");
    assert_eq!(unknown.details, Some(json!({ "layer": "2" })));
    Ok(())
}

#[test]
fn a_rule_that_names_nothing_has_null_details() {
    assert_eq!(ToolError::from(Error::ZeroDenominator).details, None);
    let history = Error::History(HistoryError::NothingToUndo);
    assert_eq!(ToolError::from(history).details, None);
}

#[test]
fn a_failed_link_carries_the_member_and_the_refusal_as_a_tool_error() -> TestResult {
    let mut ids = IdGen::new();
    let track: TrackId = ids.fresh()?;
    let member: ClipId = ids.fresh()?;
    let refusal = Error::TrackLocked { track };
    let failed = Error::Link(LinkError::LinkFailed {
        member,
        source: Box::new(refusal.clone()),
    });
    let tool_error = ToolError::from(failed);
    assert_eq!(tool_error.code, "link_failed");
    assert_eq!(
        tool_error.details,
        Some(json!({
            "member": "1",
            "source": {
                "code": "track_locked",
                "message": refusal.to_string(),
                "details": { "track": "0" },
            },
        }))
    );
    Ok(())
}
