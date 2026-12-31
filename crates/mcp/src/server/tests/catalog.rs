//! Ce que `initialize` dit du catalogue (SV-491) : la version, son
//! empreinte, et les op de chaque outil.

use rmcp::model::JsonObject;

use super::*;
use crate::server::catalog::ops;

/// Le schéma JSON `value`, en objet.
fn schema(value: Value) -> Result<JsonObject, Box<dyn StdError>> {
    match value {
        Value::Object(map) => Ok(map),
        other => Err(format!("pas un objet : {other}").into()),
    }
}

/// La version annoncée est celle du paquet, suivie de douze chiffres
/// hexadécimaux d'empreinte, et les instructions la répètent.
#[test]
fn the_announced_version_carries_a_catalog_fingerprint() -> TestResult {
    let workspace = Workspace::new()?;
    let info = testing::server(workspace.path())?.get_info();
    let version = info.server_info.version;
    let (package, fingerprint) = version.split_once('+').ok_or("aucune empreinte")?;
    assert_eq!(package, env!("CARGO_PKG_VERSION"));
    assert_eq!(fingerprint.len(), 12, "{version}");
    assert!(
        fingerprint.chars().all(|c| c.is_ascii_hexdigit()),
        "{version}"
    );
    let instructions = info.instructions.unwrap_or_default();
    assert!(instructions.contains(&version), "{instructions}");
    Ok(())
}

/// Les instructions nomment les op de chaque outil qui en a, et taisent
/// l'outil qui n'en a pas.
#[test]
fn the_instructions_list_the_ops_of_each_tool() -> TestResult {
    let workspace = Workspace::new()?;
    let info = testing::server(workspace.path())?.get_info();
    let instructions = info.instructions.unwrap_or_default();
    let listed = |tool: &str| {
        let start = format!("{tool} (");
        instructions
            .split("; ")
            .find_map(|part| part.split(&start).nth(1).map(ToOwned::to_owned))
    };
    let analyze = listed("media_analyze").ok_or("media_analyze absent")?;
    assert!(analyze.contains("silences"), "{instructions}");
    let edit = listed("timeline_edit").ok_or("timeline_edit absent")?;
    assert!(
        edit.contains("split") && edit.contains("ripple_delete"),
        "{instructions}"
    );
    assert!(listed("project_open").is_none(), "{instructions}");
    Ok(())
}

/// Les instructions disent quoi faire d'une op qu'un schéma gardé en cache
/// ne montre pas : relancer le client.
#[test]
fn the_instructions_tell_a_caching_client_to_restart() -> TestResult {
    let workspace = Workspace::new()?;
    let info = testing::server(workspace.path())?.get_info();
    let instructions = info.instructions.unwrap_or_default();
    assert!(
        instructions.contains("restart the client"),
        "{instructions}"
    );
    Ok(())
}

/// Une op de plus change la version annoncée, et paraît aux instructions.
#[test]
fn a_new_op_changes_the_announced_version() -> TestResult {
    let workspace = Workspace::new()?;
    let before = probe_server(&workspace)?.get_info();
    assert!(
        before
            .instructions
            .as_deref()
            .unwrap_or_default()
            .contains("probe_edit (inspect, ripple_delete)"),
        "{before:?}"
    );
    let production = testing::server(workspace.path())?.get_info();
    assert_ne!(before.server_info.version, production.server_info.version);
    Ok(())
}

/// Les trois formes que `schemars` écrit pour `op` sont lues, sans
/// doublon : `const` par variante, `$ref` vers un `oneOf`, `enum`.
#[test]
fn ops_are_read_from_every_shape_schemars_writes() -> TestResult {
    let variants = schema(json!({ "oneOf": [
        { "properties": { "op": { "const": "frame" } } },
        { "properties": { "op": { "const": "play" } } },
        { "properties": { "op": { "const": "frame" } } }
    ] }))?;
    assert_eq!(ops(&variants), ["frame", "play"]);
    let referenced = schema(json!({
        "$defs": { "Op": { "oneOf": [{ "const": "master_set" }] } },
        "properties": { "op": { "$ref": "#/$defs/Op" } }
    }))?;
    assert_eq!(ops(&referenced), ["master_set"]);
    let enumerated = schema(json!({ "properties": { "op": { "enum": ["create", "delete"] } } }))?;
    assert_eq!(ops(&enumerated), ["create", "delete"]);
    Ok(())
}

/// Un schéma sans propriété `op` n'a aucune op, même si ses `$defs` en
/// déclarent une qu'il ne cite pas.
#[test]
fn a_schema_without_op_has_no_ops() -> TestResult {
    let unrelated = schema(json!({
        "$defs": { "Item": { "properties": { "op": { "const": "insert" } } } },
        "properties": { "path": { "type": "string" } }
    }))?;
    assert!(ops(&unrelated).is_empty());
    Ok(())
}
