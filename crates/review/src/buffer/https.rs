//! L'adaptateur https de l'API Buffer (SV-370) : `POST` sur
//! `https://api.buffer.com`, la clé en `Authorization: Bearer`.
//!
//! **La pile TLS est passée au client**, comme `svarog-speech` passe la
//! sienne : `ring` et les certificats racine du poste, sans fournisseur
//! installé globalement. Sans redirection : une clé ne suit pas un
//! renvoi vers un autre hôte. Une réponse plus longue que
//! [`MAX_REPLY`](super::envelope::MAX_REPLY) n'est pas lue au-delà.
//!
//! Un client qui ne se construit pas ne ferme pas la fenêtre : chaque
//! requête rend alors la raison, que l'onglet dit comme un réseau
//! injoignable.

use std::sync::Arc;
use std::time::Duration;

use reqwest::{Client, Response, StatusCode};
use rustls_platform_verifier::BuilderVerifierExt;
use svarog_platform::secret::SecretString;

use super::envelope::MAX_REPLY;
use super::port::{BufferError, Graphql, Reply};

/// L'API GraphQL de Buffer.
const ENDPOINT: &str = "https://api.buffer.com";
/// Ce qu'une requête attend sa réponse entière.
const TIMEOUT: Duration = Duration::from_secs(30);

/// Le client https de Buffer.
#[derive(Debug)]
pub struct BufferHttps {
    /// Le client, ou ce qui l'a empêché de se construire.
    client: Result<Client, String>,
}

impl BufferHttps {
    /// Le client, sa pile TLS assemblée.
    #[must_use]
    pub fn new() -> Self {
        Self {
            client: client(TIMEOUT),
        }
    }
}

impl Default for BufferHttps {
    fn default() -> Self {
        Self::new()
    }
}

impl Graphql for BufferHttps {
    fn post<'a>(&'a self, key: &'a SecretString, body: Vec<u8>) -> Reply<'a> {
        Box::pin(async move {
            let client = self
                .client
                .as_ref()
                .map_err(|reason| BufferError::Unreachable(reason.clone()))?;
            let response = client
                .post(ENDPOINT)
                .bearer_auth(key.expose_secret())
                .header(reqwest::header::CONTENT_TYPE, "application/json")
                .body(body)
                .send()
                .await
                .map_err(|error| BufferError::Unreachable(error.without_url().to_string()))?;
            status(response.status())?;
            read(response).await
        })
    }
}

/// Un client https : `ring`, les versions sûres, les racines du poste,
/// sans certificat client ni redirection, qui attend `timeout` une réponse
/// entière ; ou ce qui l'a empêché de se construire. Le site Svarog
/// (`publish/https.rs`) le prend aussi.
pub(crate) fn client(timeout: Duration) -> Result<Client, String> {
    let crypto = Arc::new(rustls::crypto::ring::default_provider());
    let tls = rustls::ClientConfig::builder_with_provider(crypto)
        .with_safe_default_protocol_versions()
        .and_then(BuilderVerifierExt::with_platform_verifier)
        .map_err(|error| format!("pile TLS : {error}"))?
        .with_no_client_auth();
    Client::builder()
        .tls_backend_preconfigured(tls)
        .redirect(reqwest::redirect::Policy::none())
        .timeout(timeout)
        .user_agent("svarog-review")
        .build()
        .map_err(|error| format!("client HTTP : {error}"))
}

/// Ce que le statut `code` dit de la requête.
pub(super) fn status(code: StatusCode) -> Result<(), BufferError> {
    match code.as_u16() {
        401 => Err(BufferError::KeyRefused),
        429 => Err(BufferError::Throttled),
        500.. => Err(BufferError::Down(code.as_u16())),
        400.. => Err(BufferError::Status(code.as_u16())),
        _ => Ok(()),
    }
}

/// Le corps de `response`, lu morceau par morceau jusqu'à la borne.
async fn read(mut response: Response) -> Result<Vec<u8>, BufferError> {
    let mut body = Vec::new();
    loop {
        let chunk = response
            .chunk()
            .await
            .map_err(|error| BufferError::Unreachable(error.without_url().to_string()))?;
        let Some(chunk) = chunk else {
            return Ok(body);
        };
        if body.len() + chunk.len() > MAX_REPLY {
            return Err(BufferError::Unreadable("réponse trop longue".into()));
        }
        body.extend_from_slice(&chunk);
    }
}
