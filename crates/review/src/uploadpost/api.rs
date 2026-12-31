//! Les requêtes à l'API d'Upload-Post (lue le 26/12/2026) : la clé en
//! `Authorization: Apikey`, et ce que le statut dit. 401 une clé refusée
//! (« Invalid or expired token »), 429 la limite d'envois du mois, et pour
//! le reste la raison que le corps donne en `message` ou en `error`
//! (403 un réseau que l'offre gratuite n'ouvre pas, 404 un profil ou une
//! tâche introuvable).

use std::sync::Arc;

use serde::de::DeserializeOwned;
use serde_json::Value;
use svarog_platform::secret::SecretString;

use crate::connector::Fault;
use crate::web::{Ask, Rest, Scheme, Web, judge, read};

/// L'adresse de l'API.
pub(super) const BASE: &str = "https://api.upload-post.com";

/// L'API d'Upload-Post.
pub(super) struct Api(Rest);

impl Api {
    /// L'API sous `base`, par `web`.
    pub(super) fn new(web: Arc<Web>, base: &str) -> Self {
        Self(Rest {
            web,
            base: base.to_owned(),
            scheme: Scheme {
                header: "authorization",
                prefix: "Apikey ",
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

/// La raison d'un refus : `message`, ou `error` selon la route.
fn said(body: &Value) -> Option<String> {
    body["message"]
        .as_str()
        .or_else(|| body["error"].as_str())
        .map(str::to_owned)
}
