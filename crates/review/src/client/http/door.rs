//! Ce que la porte du serveur partagé a écrit en refusant l'attache
//! (ADR 0016).
//!
//! La porte refuse avant `rmcp`, par une erreur du client et un corps qui
//! dit le refus (`cmd/svarog-mcp/src/http/guard.rs`) : un jeton absent ou
//! faux par un `401`, l'en-tête `WWW-Authenticate: Bearer` et « jeton
//! absent ou refusé » ; un autre chemin que `/mcp` par un `404` et « seul
//! /mcp est servi », l'adresse de la fenêtre n'étant jamais complétée
//! (`address.rs`). rmcp ne garde du `401` que l'en-tête, dans
//! `StreamableHttpError::AuthRequired` : la sonde de conception de SV-240
//! n'a trouvé que lui dans l'erreur de `initialize`, le corps perdu. Du
//! `404`, il garde le statut et le corps dans le texte d'une
//! `UnexpectedServerResponse`, `HTTP 404 Not Found: seul /mcp est servi`,
//! lu dans `common/reqwest/streamable_http_client.rs` de rmcp 3.3.0.
//!
//! L'attache refusée repose donc la question une fois, par un `POST` nu au
//! même point et avec le même jeton : la porte juge le jeton et le chemin
//! avant `rmcp`, si bien que le corps envoyé n'importe pas. Le statut et le
//! corps de cette réponse sont ce que la fenêtre montre, tels quels
//! ([`Delivery::Denied`]) : un refus que le serveur a écrit ne se dit pas
//! « serveur perdu ».
//!
//! Tout autre échec de `initialize` est un serveur perdu, comme en attache
//! enfant : une connexion refusée, une redirection, une erreur du serveur.
//! La seconde réponse aussi, si son statut n'est pas celui
//! qu'`initialize` a reçu — un serveur relancé sans jeton entre les deux, à
//! qui le corps vide du `POST` nu ferait écrire un autre refus —, ou si son
//! corps ne se lit pas en UTF-8, ou passe [`BODY`] octets : la fenêtre ne
//! montre d'un refus que ce que la porte a écrit, en entier.

use std::time::Duration;

use reqwest::header::{ACCEPT, CONTENT_TYPE};
use reqwest::{Client, Response, StatusCode};
use rmcp::service::ClientInitializeError;
use rmcp::transport::streamable_http_client::StreamableHttpError;
use svarog_platform::secret::SecretString;

use super::ServerUrl;
use crate::domain::{Delivery, Refusal};

/// Le plus long corps de refus que la fenêtre lit : ceux de la porte en
/// font 23 et 19.
const BODY: usize = 4096;

/// De quoi reposer la question à la porte : le client, le point, le jeton
/// de l'attache.
pub(super) struct Door {
    pub client: Client,
    pub url: ServerUrl,
    pub token: Option<SecretString>,
    /// Le délai de la seconde requête, corps compris.
    pub patience: Duration,
}

impl Door {
    /// Ce que la fenêtre voit d'un `initialize` qui n'a pas abouti.
    pub(super) async fn answer(&self, error: &ClientInitializeError) -> Delivery {
        let Some(status) = refused(error) else {
            return Delivery::Lost;
        };
        self.knock(status)
            .await
            .map_or(Delivery::Lost, Delivery::Denied)
    }

    /// Le refus de la porte, son statut et son corps, si la réponse porte
    /// `status` ; `None` pour toute autre réponse, ou aucune.
    async fn knock(&self, status: StatusCode) -> Option<Refusal> {
        let mut request = self
            .client
            .post(self.url.as_str())
            .header(ACCEPT, "application/json, text/event-stream")
            .header(CONTENT_TYPE, "application/json")
            .body("{}")
            .timeout(self.patience);
        if let Some(token) = &self.token {
            request = request.bearer_auth(token.expose_secret());
        }
        let response = request.send().await.ok()?;
        if response.status() != status {
            return None;
        }
        let code = response.status().as_str().to_owned();
        let message = body(response).await?;
        Some(Refusal { code, message })
    }
}

/// L'erreur du client qu'`initialize` a reçue de la porte, s'il en a reçu
/// une.
fn refused(error: &ClientInitializeError) -> Option<StatusCode> {
    let ClientInitializeError::TransportError { error, .. } = error else {
        return None;
    };
    match error
        .error
        .downcast_ref::<StreamableHttpError<reqwest::Error>>()?
    {
        StreamableHttpError::AuthRequired(_) => Some(StatusCode::UNAUTHORIZED),
        StreamableHttpError::UnexpectedServerResponse(said) => client_error(said),
        _ => None,
    }
}

/// Le statut d'une réponse que rmcp n'attendait pas, qu'il écrit en tête de
/// son texte, `HTTP 404 Not Found: <corps>`, s'il dit une erreur du client.
/// Un autre texte, d'une autre version de rmcp, rend `None` : le serveur
/// est alors dit perdu, comme avant que la fenêtre ne lise ce statut.
fn client_error(said: &str) -> Option<StatusCode> {
    let code = said.strip_prefix("HTTP ")?.get(..3)?;
    let status = StatusCode::from_bytes(code.as_bytes()).ok()?;
    status.is_client_error().then_some(status)
}

/// Le corps de `response`, s'il se lit en UTF-8 et ne passe pas [`BODY`]
/// octets.
async fn body(mut response: Response) -> Option<String> {
    let mut bytes = Vec::new();
    while let Some(chunk) = response.chunk().await.ok()? {
        if bytes.len() + chunk.len() > BODY {
            return None;
        }
        bytes.extend_from_slice(&chunk);
    }
    String::from_utf8(bytes).ok()
}
