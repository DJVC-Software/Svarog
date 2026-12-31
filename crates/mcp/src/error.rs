//! L'erreur qu'un outil rend quand il refuse (ADR 0007) : un code stable en
//! `snake_case`, le message du domaine, et ce que le refus nomme.
//!
//! Elle voyage dans un résultat d'outil `is_error: true`, jamais dans une
//! erreur JSON-RPC : le client montre le résultat à l'agent, qui lit `code`
//! et réagit ; une erreur de protocole lui arrive opaque, et reste à ce que
//! le serveur ne peut pas router — outil inconnu, paramètres hors schéma.
//! La table des codes de chaque domaine vit dans son fichier (`timeline`,
//! `project`, `media`, `render`, `speech`), et SV-163 les publie. Les
//! quatre tables qui nomment une entité du projet en écrivent
//! l'identifiant par la même fonction, `text` : une seule grammaire pour
//! ce que l'agent recopiera. Celle de `speech` n'en nomme aucune.
//!
//! Les codes que l'adaptateur refuse de son propre chef, hors domaine,
//! sont dans `adapter.rs` : un code étant unique sur tout le serveur, tous
//! domaines confondus, il fallait un endroit où les lire en face des
//! tables.
//!
//! Ce qui empêche un outil de répondre sans être un refus — un verrou
//! empoisonné — est une [`ToolFailure::Broken`], donc une erreur JSON-RPC :
//! une défaillance du serveur ne se corrige pas en changeant l'appel
//! (ADR 0007).

use rmcp::handler::server::tool::IntoCallToolResult;
use rmcp::model::{CallToolResponse, CallToolResult, ErrorData};
use serde::Serialize;
use serde_json::{Value, json};

pub(crate) mod adapter;
mod media;
mod project;
mod render;
pub(crate) mod speech;
mod timeline;

/// Ce qu'un outil rend quand il refuse : `{ code, message, details }`.
///
/// `code` est le contrat avec l'agent : `snake_case`, unique sur tout le
/// serveur, jamais renommé, jamais réattribué. `message` est celui du
/// domaine, en français, tel que la CLI le montre ; l'agent ne le lit pas
/// pour décider. `details` porte les identifiants que le refus nomme, en
/// chaîne, ou `null`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, thiserror::Error)]
#[error("{code} : {message}")]
pub struct ToolError {
    /// Code stable : ce à quoi l'agent réagit.
    pub code: &'static str,
    /// Le message du refus, sans point final.
    pub message: String,
    /// Ce que le refus nomme — identifiants en chaîne —, ou `null`.
    pub details: Option<Value>,
}

/// Une erreur d'outil sans détails : le code et le message.
pub fn tool_error(code: &'static str, message: impl Into<String>) -> ToolError {
    ToolError {
        code,
        message: message.into(),
        details: None,
    }
}

impl ToolError {
    /// La même erreur, avec ce que le refus nomme.
    #[must_use]
    pub fn with_details(mut self, details: Value) -> Self {
        self.details = Some(details);
        self
    }

    /// Le résultat d'outil en erreur : `{ code, message, details }` en
    /// contenu structuré et, pour un client qui ne lit que le texte, le
    /// même JSON en bloc texte ; `is_error: true`.
    #[must_use]
    pub fn into_call_result(self) -> CallToolResult {
        CallToolResult::structured_error(json!(self))
    }
}

impl From<ToolError> for CallToolResult {
    fn from(error: ToolError) -> Self {
        error.into_call_result()
    }
}

// Ce que le routeur d'outils de rmcp consomme : un outil qui rend
// `Result<_, ToolError>` répond par un résultat en erreur, jamais par une
// erreur JSON-RPC.
impl IntoCallToolResult for ToolError {
    fn into_call_tool_result(self) -> Result<CallToolResponse, ErrorData> {
        Ok(self.into_call_result().into())
    }
}

/// Ce qui empêche un outil de rendre sa réponse.
///
/// L'ADR 0007 trace la frontière : un refus que l'agent lit et corrige est
/// un résultat d'outil ([`ToolFailure::Refused`]) ; une défaillance du
/// serveur, sans rapport avec l'appel et qu'aucun appel différent ne
/// corrigerait, reste une erreur JSON-RPC ([`ToolFailure::Broken`], `-32603`
/// pour un verrou empoisonné). Un outil rend `Result<_, ToolFailure>` et
/// `?` convertit ses refus.
#[derive(Debug)]
pub enum ToolFailure {
    /// Le refus du domaine ou de la frontière, avec son code.
    Refused(ToolError),
    /// Le serveur ne peut pas servir l'appel : le client rend l'erreur
    /// opaque à l'agent, et c'est ce qu'elle est.
    Broken(ErrorData),
}

impl From<ToolError> for ToolFailure {
    fn from(error: ToolError) -> Self {
        Self::Refused(error)
    }
}

impl IntoCallToolResult for ToolFailure {
    fn into_call_tool_result(self) -> Result<CallToolResponse, ErrorData> {
        match self {
            Self::Refused(error) => error.into_call_tool_result(),
            Self::Broken(error) => Err(error),
        }
    }
}

/// L'identifiant d'une entité du domaine en chaîne décimale (ADR 0007), par
/// la forme que le domaine lui donne : l'entier qu'il enveloppe.
///
/// Partagée par les tables de codes et par les réponses qui nomment une
/// entité : deux grammaires pour une valeur que l'agent recopie d'une
/// réponse dans un paramètre en feraient deux valeurs.
pub(crate) fn text(id: impl Serialize) -> Value {
    // `to_value` d'un entier n'échoue pas ; s'il le faisait, `null` dirait à
    // l'agent ce qu'un identifiant absent lui dit.
    serde_json::to_value(id).map_or(Value::Null, |raw| Value::String(raw.to_string()))
}

#[cfg(test)]
mod tests {
    use std::error::Error as StdError;

    use super::*;

    type TestResult = Result<(), Box<dyn StdError>>;

    #[test]
    fn a_tool_error_is_a_result_flagged_in_error_with_the_three_fields() {
        let result = tool_error("no_project", "aucun projet ouvert").into_call_result();
        assert_eq!(result.is_error, Some(true));
        assert_eq!(
            result.structured_content,
            Some(json!({
                "code": "no_project",
                "message": "aucun projet ouvert",
                "details": null,
            }))
        );
    }

    #[test]
    fn the_text_block_carries_the_same_json_as_the_structured_content() -> TestResult {
        let error = tool_error("unknown_clip", "clip ClipId(3) inconnu")
            .with_details(json!({ "clip": "3" }));
        let result = CallToolResult::from(error);
        let structured = result
            .structured_content
            .ok_or("contenu structuré absent")?;
        assert_eq!(result.content.len(), 1, "un seul bloc");
        let text = result
            .content
            .first()
            .and_then(|block| block.as_text())
            .ok_or("un bloc texte")?;
        let parsed: Value = serde_json::from_str(&text.text)?;
        assert_eq!(parsed, structured);
        assert_eq!(parsed["details"]["clip"], "3");
        Ok(())
    }

    #[test]
    fn the_router_side_conversion_is_a_completed_result_not_a_protocol_error() -> TestResult {
        let response = tool_error("no_project", "aucun projet ouvert").into_call_tool_result()?;
        let CallToolResponse::Complete(result) = response else {
            return Err("résultat achevé attendu".into());
        };
        assert_eq!(result.is_error, Some(true));
        Ok(())
    }

    #[test]
    fn display_gives_the_code_then_the_message() {
        let error = tool_error("track_locked", "piste TrackId(0) verrouillée");
        assert_eq!(
            error.to_string(),
            "track_locked : piste TrackId(0) verrouillée"
        );
    }
}
