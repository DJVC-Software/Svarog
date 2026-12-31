//! Ce que le serveur fait d'un appel d'outil : ce qui passe le schéma, ce
//! qu'il refuse, et sous quelle forme.
//!
//! Le refus de schéma est celui du routeur de `rmcp` : il ne se déduit pas,
//! il se mesure. Les quatre cas de l'ADR 0007 — champ absent, type faux,
//! champ inconnu, membre d'énumération inconnu — passent chacun par une
//! session réelle, sur l'outil d'épreuve du module parent.

use super::*;

/// Le résultat d'un appel de l'outil d'épreuve, tel que l'agent le lit.
async fn call_probe(arguments: Value) -> Result<Value, Box<dyn StdError>> {
    let workspace = Workspace::new()?;
    let mut session = Session::serve(probe_server(&workspace)?);
    let result = session.call(PROBE, arguments).await?;
    session.end().await?;
    Ok(result)
}

/// Un refus de schéma de l'ADR 0007 : `invalid_params`, la phrase de `serde`
/// derrière l'annonce, `details` nul.
fn assert_out_of_schema(result: &Value, phrase: &str) -> TestResult {
    assert_eq!(result["isError"], json!(true), "{result}");
    let Some(refusal) = result["structuredContent"].as_object() else {
        return Err(format!("contenu structuré absent : {result}").into());
    };
    // Indexer une clé absente rend `null` : c'est la liste des clés, et elle
    // seule, qui tient la forme à trois champs de l'ADR.
    let mut keys: Vec<&str> = refusal.keys().map(String::as_str).collect();
    keys.sort_unstable();
    assert_eq!(keys, ["code", "details", "message"], "{result}");
    assert_eq!(refusal["code"], json!("invalid_params"), "{result}");
    assert_eq!(refusal["details"], Value::Null, "{result}");
    let message = refusal["message"].as_str().ok_or("message absent")?;
    let reason = message
        .strip_prefix("paramètres hors schéma : ")
        .ok_or_else(|| format!("annonce absente : {message}"))?;
    assert!(reason.contains(phrase), "{message}");
    Ok(())
}

#[tokio::test]
async fn a_missing_parameter_is_refused_as_out_of_schema() -> TestResult {
    assert_out_of_schema(&call_probe(json!({})).await?, "missing field `clip_id`")
}

#[tokio::test]
async fn a_parameter_of_the_wrong_type_is_refused_as_out_of_schema() -> TestResult {
    let result = call_probe(json!({ "clip_id": 12 })).await?;
    assert_out_of_schema(&result, "invalid type: integer `12`")
}

#[tokio::test]
async fn an_unknown_parameter_is_refused_as_out_of_schema() -> TestResult {
    let result = call_probe(json!({ "clip_id": "12", "bogus": true })).await?;
    assert_out_of_schema(&result, "unknown field `bogus`")
}

/// Le quatrième cas hors schéma de l'ADR 0007, § « Erreurs » : un membre
/// d'énumération que le schéma ne connaît pas.
#[tokio::test]
async fn an_unknown_enumeration_member_is_refused_as_out_of_schema() -> TestResult {
    let result = call_probe(json!({ "clip_id": "12", "op": "bogus" })).await?;
    assert_out_of_schema(&result, "unknown variant `bogus`")
}

/// L'autre forme de refus que l'ADR admet : un outil inconnu ou désactivé
/// reste une erreur JSON-RPC du routeur, jamais un résultat d'outil — la
/// réécriture ne le voit pas passer.
#[tokio::test]
async fn a_call_to_an_unknown_tool_is_a_protocol_error() -> TestResult {
    let workspace = Workspace::new()?;
    let mut session = Session::serve(probe_server(&workspace)?);
    let reply = session
        .ask(
            "tools/call",
            json!({ "name": "timeline_edit", "arguments": { "clip_id": "12" } }),
        )
        .await?;
    session.end().await?;
    assert!(reply.get("result").is_none(), "{reply}");
    assert_eq!(reply["error"]["code"], json!(-32602), "{reply}");
    let message = reply["error"]["message"].as_str().ok_or("message absent")?;
    assert!(message.contains("tool not found"), "{message}");
    Ok(())
}

/// La réécriture ne se saisit que du refus du routeur : celui de l'outil
/// porte déjà son code.
#[tokio::test]
async fn a_refusal_from_the_tool_keeps_its_own_code() -> TestResult {
    let result = call_probe(json!({ "clip_id": "0" })).await?;
    assert_eq!(result["isError"], json!(true), "{result}");
    assert_eq!(
        result["structuredContent"]["code"],
        json!("unknown_clip"),
        "{result}"
    );
    Ok(())
}

#[tokio::test]
async fn parameters_within_the_schema_reach_the_tool() -> TestResult {
    let result = call_probe(json!({ "clip_id": "12", "op": "ripple_delete", "limit": 3 })).await?;
    assert_ne!(result["isError"], json!(true), "{result}");
    assert_eq!(
        result["content"][0]["text"],
        json!("12 Some(RippleDelete) Some(3)"),
        "{result}"
    );
    Ok(())
}
