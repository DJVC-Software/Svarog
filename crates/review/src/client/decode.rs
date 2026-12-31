//! Une réponse d'outil, telle que la lecture la juge : la forme attendue,
//! un refus tel que le serveur l'écrit, ou rien de lisible.
//!
//! Le contrat est le JSON des outils (ADR 0007), pas les types du serveur :
//! la fenêtre n'en lit que les champs qu'elle montre, et ignore les
//! autres. Un refus d'outil voyage dans un résultat `is_error`, `code` et
//! `message` en tête ; une erreur JSON-RPC est ce que le serveur ne sait
//! pas router, et la fenêtre n'y a rien à lire, sauf à la lecture de la
//! ressource du projet, qui n'a pas de résultat `is_error` et porte son
//! refus en `data` (`current.rs`).

use rmcp::model::CallToolResult;
use rmcp::service::ServiceError;
use serde::de::DeserializeOwned;
use serde_json::Value;

use crate::domain::{Delivery, Refusal, Said};

/// Pourquoi un appel, ou une lecture de plusieurs pages, n'a pas rendu la
/// forme attendue.
#[derive(Debug)]
pub(super) enum Failure {
    /// L'outil a refusé.
    Refused(Refusal),
    /// Ni la forme attendue ni un refus : une erreur de protocole, ou une
    /// réponse qui ne se lit pas.
    Unexpected,
    /// Les pages d'une lecture ne portent pas le même rang d'historique, à
    /// chaque reprise : la timeline a bougé pendant la lecture (`read.rs`).
    Moved,
    /// Le serveur n'est plus au bout du transport.
    Lost,
}

impl Failure {
    /// Ce que la fenêtre en dit au-dessus de la scène ; `None` pour un
    /// serveur perdu, qui n'a plus de scène au-dessus de laquelle parler.
    pub(super) fn said(self) -> Option<Said> {
        match self {
            Self::Refused(refusal) => Some(Said::Refused(refusal)),
            Self::Unexpected => Some(Said::Unexpected),
            Self::Moved => Some(Said::Stale),
            Self::Lost => None,
        }
    }
}

impl From<Failure> for Delivery {
    fn from(failure: Failure) -> Self {
        match failure {
            Failure::Refused(refusal) => Self::Refused(refusal),
            Failure::Unexpected => Self::Unexpected,
            Failure::Moved => Self::Moved,
            Failure::Lost => Self::Lost,
        }
    }
}

/// Le contenu structuré de `result`, lu dans la forme `T` s'il n'est pas
/// un refus.
///
/// Un refus qui ne porte pas son `message` ne se lit pas : la fenêtre ne
/// montre un refus que tel que le serveur l'écrit, et n'en invente pas la
/// moitié qui manque.
pub(super) fn answer<T: DeserializeOwned>(
    result: Result<CallToolResult, ServiceError>,
) -> Result<T, Failure> {
    let result = result.map_err(|error| failed(&error))?;
    let content = result.structured_content.ok_or(Failure::Unexpected)?;
    if result.is_error == Some(true) {
        return Err(parse(content).map_or(Failure::Unexpected, Failure::Refused));
    }
    parse(content).ok_or(Failure::Unexpected)
}

/// Un appel qui n'a pas de réponse : le serveur n'est plus au bout du
/// transport, ou il a répondu par une erreur de protocole.
pub(super) fn failed(error: &ServiceError) -> Failure {
    match error {
        ServiceError::TransportClosed | ServiceError::TransportSend(_) => Failure::Lost,
        _ => Failure::Unexpected,
    }
}

/// `content` dans la forme `T`, ou rien : la fenêtre n'a pas à savoir quel
/// champ manquait.
pub(super) fn parse<T: DeserializeOwned>(content: Value) -> Option<T> {
    serde_json::from_value(content).ok()
}
