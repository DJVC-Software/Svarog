//! Ce que l'audit des descriptions nomme, et ce que la réécriture laisse
//! passer.
//!
//! Le refus de schéma lui-même se mesure sur une session réelle, dans
//! `server/tests.rs` : ici, seuls les résultats qui ne sont *pas* un refus de
//! schéma, pour que la réécriture ne mange pas ce qui porte déjà un code.

use rmcp::model::{CallToolResult, ContentBlock};
use serde_json::json;

use super::*;

/// Le schéma d'une structure à un champ décrit et un champ nu.
fn schema(description: &str) -> JsonObject {
    let Value::Object(schema) = json!({
        "type": "object",
        "properties": {
            "clip_id": { "type": "string", "description": "L'identifiant du clip." },
            "limit": { "type": "integer", "description": description },
        },
        "required": ["clip_id"],
        "additionalProperties": false,
    }) else {
        unreachable!("l'objet littéral ci-dessus est un objet")
    };
    schema
}

#[test]
fn a_fully_described_schema_names_nothing() {
    assert_eq!(
        undescribed_fields(&schema("Le nombre d'éléments.")),
        Vec::<String>::new()
    );
}

#[test]
fn a_field_without_a_description_is_named() {
    let Value::Object(nu) = json!({
        "type": "object",
        "properties": { "limit": { "type": "integer" } },
    }) else {
        unreachable!("l'objet littéral ci-dessus est un objet")
    };
    assert_eq!(undescribed_fields(&nu), ["limit"]);
}

#[test]
fn a_blank_description_counts_as_missing() {
    assert_eq!(undescribed_fields(&schema("   ")), ["limit"]);
}

#[test]
fn a_nested_field_is_named_under_the_field_that_carries_it() {
    let Value::Object(nested) = json!({
        "type": "object",
        "properties": {
            "range": {
                "type": "object",
                "description": "L'intervalle visé.",
                "properties": { "start": { "type": "string" } },
            },
        },
    }) else {
        unreachable!("l'objet littéral ci-dessus est un objet")
    };
    assert_eq!(undescribed_fields(&nested), ["range.start"]);
}

/// `schemars` sort les structures imbriquées sous `$defs` et les référence
/// par `$ref` : le chemin repart du nom de la définition, seul nom que le
/// schéma en donne.
#[test]
fn a_field_of_a_definition_is_named_under_that_definition() {
    let Value::Object(defs) = json!({
        "type": "object",
        "properties": { "range": { "$ref": "#/$defs/Range", "description": "L'intervalle." } },
        "$defs": {
            "Range": {
                "type": "object",
                "properties": { "start": { "type": "string" } },
            },
        },
    }) else {
        unreachable!("l'objet littéral ci-dessus est un objet")
    };
    assert_eq!(undescribed_fields(&defs), ["Range.start"]);
}

#[test]
fn a_refusal_that_already_carries_a_code_is_left_alone() {
    let refusal = CallToolResult::from(tool_error("unknown_clip", "clip ClipId(3) inconnu"));
    let CallToolResponse::Complete(rewritten) = rewrite_schema_refusal(refusal.clone().into())
    else {
        unreachable!("un résultat achevé entre, un résultat achevé sort")
    };
    assert_eq!(rewritten.structured_content, refusal.structured_content);
}

#[test]
fn a_successful_result_is_left_alone() {
    let success = CallToolResult::success(vec![ContentBlock::text("12")]);
    let CallToolResponse::Complete(rewritten) = rewrite_schema_refusal(success.clone().into())
    else {
        unreachable!("un résultat achevé entre, un résultat achevé sort")
    };
    assert_eq!(rewritten.is_error, success.is_error);
    assert_eq!(rewritten.structured_content, None);
}

/// Seul un refus se réécrit : un succès dont le texte ressemblerait à
/// l'annonce du routeur reste un succès. C'est `is_error` qui le tient, et
/// non l'annonce.
#[test]
fn a_success_is_left_alone_even_when_its_text_reads_like_the_routers() {
    let success = CallToolResult::success(vec![ContentBlock::text(
        "failed to deserialize parameters: missing field `clip_id`",
    )]);
    let CallToolResponse::Complete(rewritten) = rewrite_schema_refusal(success.into()) else {
        unreachable!("un résultat achevé entre, un résultat achevé sort")
    };
    assert_eq!(rewritten.structured_content, None);
}

/// Un outil peut refuser par un bloc texte nu qui n'est pas celui du
/// routeur ; la réécriture ne s'en saisit pas.
#[test]
fn a_bare_text_refusal_that_is_not_the_routers_is_left_alone() {
    let other = CallToolResult::error(vec![ContentBlock::text("échec de l'outil")]);
    let CallToolResponse::Complete(rewritten) = rewrite_schema_refusal(other.into()) else {
        unreachable!("un résultat achevé entre, un résultat achevé sort")
    };
    assert_eq!(rewritten.structured_content, None);
}

#[test]
fn a_field_whose_schema_admits_one_value_needs_no_sentence_but_any_other_does()
-> Result<(), Box<dyn std::error::Error>> {
    let schema = json!({
        "type": "object",
        "properties": {
            "op": { "const": "split", "type": "string" },
            "track_id": { "type": "string" },
        },
    });
    let object = schema.as_object().ok_or("schéma sans objet")?;
    // Le discriminant se décrit par sa valeur ; le champ voisin, non.
    assert_eq!(undescribed_fields(object), vec!["track_id".to_owned()]);
    Ok(())
}
