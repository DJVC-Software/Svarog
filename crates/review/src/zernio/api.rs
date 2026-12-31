//! Les requêtes à l'API v2 de Zernio (lue le 26/12/2026) : la clé en
//! `Authorization: Bearer`, et ce que le statut dit. 401 une clé refusée
//! (`invalid_credentials`), 429 un quota (`rate_limited`), et pour le reste
//! le message de l'objet `error`, que Zernio rend à chaque échec (402 un
//! paiement manquant, 404 un post introuvable).

use std::sync::Arc;

use serde::de::DeserializeOwned;
use serde_json::Value;
use svarog_platform::secret::SecretString;

use crate::connector::Fault;
use crate::web::{Ask, Rest, Scheme, Web, judge, read};

/// L'adresse de l'API.
pub(super) const BASE: &str = "https://api.zernio.com/v2";

/// L'API de Zernio.
pub(super) struct Api(Rest);

impl Api {
    /// L'API sous `base`, par `web`.
    pub(super) fn new(web: Arc<Web>, base: &str) -> Self {
        Self(Rest {
            web,
            base: base.to_owned(),
            scheme: Scheme {
                header: "authorization",
                prefix: "Bearer ",
            },
        })
    }

    /// `ask` avec `key` ; la réponse lue en `T`.
    pub(super) async fn call<T: DeserializeOwned>(
        &self,
        key: &SecretString,
        ask: Ask,
    ) -> Result<T, Fault> {
        let answer = judge(self.0.send(key, ask).await?, said)?;
        read(&answer)
    }
}

/// Le message de l'objet `error`.
fn said(body: &Value) -> Option<String> {
    body["error"]["message"].as_str().map(str::to_owned)
}
