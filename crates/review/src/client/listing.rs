//! Ce que `tools/list` publie, tel que la fenêtre le lit : le nom de chaque
//! outil, et les préréglages que `render_start` accepte (SV-352).
//!
//! **Les préréglages viennent du schéma, jamais d'une liste recopiée.** Le
//! paramètre `preset` de `render_start`, sa définition suivie quand le
//! schéma la nomme par un `$ref` local (`#/$defs/<nom>`), puis le `const` de
//! chacun des membres de son `oneOf`, dans leur ordre : la forme que
//! `schemars` écrit pour l'énumération du serveur
//! (`crates/mcp/src/tools/render/params.rs`). Un schéma d'une autre forme
//! n'en donne aucun, et le panneau d'export n'a rien à lancer.

use rmcp::model::{JsonObject, Tool};
use serde_json::Value;

use crate::domain::Listing;

/// L'outil qui lance un rendu.
const START: &str = "render_start";

/// Son paramètre qui nomme la forme de la sortie.
const PRESET: &str = "preset";

/// Le préfixe d'une définition locale du schéma.
const DEFINITIONS: &str = "#/$defs/";

/// Les noms de `tools`, et les préréglages de `render_start` s'il est
/// publié.
pub(super) fn listing(tools: Vec<Tool>) -> Listing {
    let start = tools.iter().find(|tool| tool.name == START);
    let presets = start
        .map(|tool| presets(&tool.input_schema))
        .unwrap_or_default();
    Listing {
        tools: tools.into_iter().map(|tool| tool.name.into()).collect(),
        presets,
    }
}

/// Le `const` de chaque membre du `oneOf` que `preset` déclare dans
/// `schema`.
fn presets(schema: &JsonObject) -> Vec<String> {
    let preset = schema
        .get("properties")
        .and_then(|properties| properties.get(PRESET));
    let members = preset
        .and_then(|preset| resolved(schema, preset))
        .and_then(|preset| preset.get("oneOf"))
        .and_then(Value::as_array);
    members
        .into_iter()
        .flatten()
        .filter_map(|member| member.get("const")?.as_str().map(str::to_owned))
        .collect()
}

/// `schema`, ou la définition de `root` que son `$ref` local nomme.
fn resolved<'s>(root: &'s JsonObject, schema: &'s Value) -> Option<&'s Value> {
    let Some(reference) = schema.get("$ref").and_then(Value::as_str) else {
        return Some(schema);
    };
    let name = reference.strip_prefix(DEFINITIONS)?;
    root.get("$defs")?.get(name)
}
