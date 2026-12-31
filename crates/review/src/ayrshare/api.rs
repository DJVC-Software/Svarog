//! Les requêtes à l'API d'Ayrshare (lue le 26/12/2026) : la clé en
//! `Authorization: Bearer`, et ce que le statut dit. 401 une clé refusée,
//! 429 la limite de 300 requêtes par 5 minutes ou le quota mensuel de
//! posts, et pour le reste le `message` qu'Ayrshare rend, en tête ou dans
//! `errors` (400 un réseau non relié, un doublon ; 403 un profil suspendu).

use std::sync::Arc;

use serde::de::DeserializeOwned;
use serde_json::Value;
use svarog_platform::secret::SecretString;

use crate::connector::Fault;
use crate::web::{Ask, Rest, Scheme, Web, judge, read};

/// L'adresse de l'API.
pub(super) const BASE: &str = "https://api.ayrshare.com/api";
/// Le code d'Ayrshare pour un historique vide sur la fenêtre demandée.
pub(super) const NO_HISTORY: i64 = 221;

/// L'API d'Ayrshare.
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

    /// `ask` avec `key`, la réponse brute ; un historique vide n'est pas
    /// un échec, il rend `null`.
    pub(super) async fn history(&self, key: &SecretString, ask: Ask) -> Result<Value, Fault> {
        let answer = self.0.send(key, ask).await?;
        let body: Value = serde_json::from_slice(&answer.body).unwrap_or_default();
        if answer.status == 400 && body["code"].as_i64() == Some(NO_HISTORY) {
            return Ok(Value::Null);
        }
        read(&judge(answer, said)?)
    }
}

/// La raison d'un refus : le `message` de tête, ou celui de la première
/// erreur, et ses `details` s'il y en a.
pub(super) fn said(body: &Value) -> Option<String> {
    let first = &body["errors"][0];
    let message = body["message"]
        .as_str()
        .or_else(|| first["message"].as_str())?;
    match body["details"]
        .as_str()
        .or_else(|| first["details"].as_str())
    {
        Some(details) => Some(format!("{message} {details}")),
        None => Some(message.to_owned()),
    }
}
