//! Le schéma JSON d'un outil : généré depuis sa structure de paramètres,
//! jamais écrit à la main (ADR 0007).
//!
//! `schemars` tire le schéma des types et la doc rustdoc de chaque champ en
//! devient la description ; [`undescribed_fields`] dit ce qui n'en a pas, et
//! le test de `tools/list` le passe sur chaque outil publié.
//!
//! Ce que le schéma refuse n'atteint jamais l'outil : le routeur de `rmcp`
//! rend alors un résultat d'outil à un seul bloc texte, sans code ni contenu
//! structuré. `rewrite_schema_refusal` le remet dans la forme à trois
//! champs de l'ADR — `invalid_params` —, pour que l'agent n'ait qu'une seule
//! forme de refus à lire.
//!
//! `described_tool` est la seule fabrique d'un outil publié : un nom, une
//! description, et le schéma tiré de la structure de ses paramètres.

use std::any::Any;

use rmcp::handler::server::tool::schema_for_input;
use rmcp::model::{CallToolResponse, CallToolResult, JsonObject, Tool};
use rmcp::schemars::JsonSchema;
use serde_json::Value;

use crate::error::adapter::INVALID_PARAMS;
use crate::error::tool_error;

/// Le schéma des paramètres d'un outil ne se génère pas : `schemars` a
/// refusé sa structure.
///
/// Le serveur ne démarre pas sur ce refus. Publier les autres outils
/// laisserait l'agent lire un catalogue amputé sans qu'il puisse le savoir,
/// et `tools/list` est le contrat (ADR 0007, « Versionnage »).
#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
#[error("schéma des paramètres de {tool} : {reason}")]
pub struct SchemaError {
    /// L'outil dont les paramètres ont été refusés.
    pub tool: &'static str,
    /// Ce que `rmcp` en dit.
    pub reason: String,
}

/// Un outil publiable : son nom `domaine_action`, sa description, et le
/// schéma de `P`, généré par `schemars`.
///
/// # Errors
///
/// [`SchemaError`] si `schemars` refuse `P`.
pub(crate) fn described_tool<P: JsonSchema + Any>(
    name: &'static str,
    description: &'static str,
) -> Result<Tool, SchemaError> {
    let schema = schema_for_input::<P>().map_err(|reason| SchemaError { tool: name, reason })?;
    Ok(Tool::new(name, description, schema))
}

/// Ce que `rmcp` 3.3.0 écrit devant la phrase de `serde` quand les paramètres
/// ne se désérialisent pas (`handler/server/tool.rs`, `router/tool.rs`). Une
/// montée de version qui la change fait échouer le test de la réécriture,
/// jamais l'agent.
const RMCP_REFUSAL_PREFIX: &str = "failed to deserialize parameters: ";

#[cfg(test)]
mod tests;

/// Les champs du schéma dont la description manque ou est vide, par leur
/// chemin pointé — `clip_id`, `range.start`, ou le nom de la définition qui
/// les porte pour une structure imbriquée.
///
/// Un champ sans description coûte à l'agent une lecture qu'il ne peut pas
/// faire : le nom seul ne dit ni la forme d'un temps, ni celle d'un
/// identifiant, ni la valeur par défaut d'un paramètre facultatif. Chaque
/// ticket d'outil passe les schémas qu'il publie ici (ADR 0007,
/// « Paramètres et réponses »). Un champ à valeur unique (`const`) fait
/// exception : il n'a qu'une valeur, que le schéma écrit, et c'est l'objet
/// qui le porte qui dit ce qu'elle nomme.
#[must_use]
pub fn undescribed_fields(schema: &JsonObject) -> Vec<String> {
    let mut missing = Vec::new();
    walk_schema(schema, "", &mut missing);
    missing
}

/// Le refus de schéma du routeur, remis dans la forme de l'ADR 0007 : code
/// `invalid_params`, `message` en `paramètres hors schéma : ` suivi de la
/// phrase de `serde`, `details` à `null`.
///
/// Tout autre résultat traverse inchangé — un refus de l'outil lui-même porte
/// déjà son code en contenu structuré.
pub(crate) fn rewrite_schema_refusal(response: CallToolResponse) -> CallToolResponse {
    let CallToolResponse::Complete(result) = &response else {
        return response;
    };
    let Some(reason) = refusal_reason(result) else {
        return response;
    };
    let refusal = tool_error(INVALID_PARAMS, format!("paramètres hors schéma : {reason}"));
    CallToolResult::from(refusal).into()
}

/// La phrase de `serde` d'un refus de schéma du routeur, ou `None` si le
/// résultat n'en est pas un.
///
/// C'est l'annonce de `rmcp` qui le reconnaît : un refus d'outil porte du
/// JSON dans son bloc texte, qui ne commence jamais par elle. `is_error`
/// n'est pas redondant pour autant — il borne la réécriture aux résultats
/// qui refusent, qu'aucun succès ne puisse y tomber par la seule
/// ressemblance de son texte.
fn refusal_reason(result: &CallToolResult) -> Option<&str> {
    if result.is_error != Some(true) {
        return None;
    }
    let [block] = result.content.as_slice() else {
        return None;
    };
    block.as_text()?.text.strip_prefix(RMCP_REFUSAL_PREFIX)
}

fn walk(node: &Value, path: &str, missing: &mut Vec<String>) {
    match node {
        Value::Object(map) => walk_schema(map, path, missing),
        Value::Array(items) => {
            for item in items {
                walk(item, path, missing);
            }
        }
        _ => {}
    }
}

/// Les mots-clés qui portent des champs se lisent par leur sens ;
/// `oneOf`, `items`, `allOf` et les autres se traversent tels quels.
fn walk_schema(schema: &JsonObject, path: &str, missing: &mut Vec<String>) {
    for (keyword, node) in schema {
        match keyword.as_str() {
            "properties" => walk_properties(node, path, missing),
            "$defs" => walk_definitions(node, missing),
            _ => walk(node, path, missing),
        }
    }
}

fn walk_properties(properties: &Value, path: &str, missing: &mut Vec<String>) {
    let Some(fields) = properties.as_object() else {
        return;
    };
    for (name, field) in fields {
        let field_path = if path.is_empty() {
            name.clone()
        } else {
            format!("{path}.{name}")
        };
        if !is_described(field) {
            missing.push(field_path.clone());
        }
        walk(field, &field_path, missing);
    }
}

/// `schemars` range les structures imbriquées sous `$defs` et les référence
/// par `$ref` : le chemin d'un champ y repart du nom de la définition, seul
/// nom que le schéma en donne.
fn walk_definitions(definitions: &Value, missing: &mut Vec<String>) {
    let Some(named) = definitions.as_object() else {
        return;
    };
    for (name, definition) in named {
        walk(definition, name, missing);
    }
}

/// Un champ est décrit par sa phrase — ou par sa valeur, quand le schéma
/// n'en admet qu'une.
///
/// Un `const` ne laisse rien à deviner : il n'a qu'une valeur, que le
/// schéma écrit, et c'est l'objet qui le porte qui dit ce qu'elle nomme.
/// C'est le cas du discriminant d'un outil composé — le `op` de
/// `timeline_edit`, que `schemars` écrit `{ "const": "split" }` sous une
/// forme dont la description dit ce que `split` fait. Exiger une phrase de
/// plus ferait écrire vingt fois « l'opération demandée », que l'agent lit
/// sans rien y apprendre.
fn is_described(field: &Value) -> bool {
    if field.get("const").is_some() {
        return true;
    }
    field
        .get("description")
        .and_then(Value::as_str)
        .is_some_and(|text| !text.trim().is_empty())
}
