//! Les requêtes JSON des services de programmation (SV-496) : une adresse
//! de base, la clé d'API dans l'en-tête que le service nomme, un corps
//! JSON. Le jugement du statut est commun (401 une clé refusée, 429 un
//! quota, 5xx une panne) ; ce que le service dit d'un refus, chacun le
//! lit dans sa forme (`said`).

use std::sync::Arc;

use reqwest::{Method, Url};
use serde::de::DeserializeOwned;
use serde_json::Value;
use svarog_platform::secret::SecretString;

use super::http::{Answer, Web, plain};
use crate::connector::Fault;

/// Comment un service lit sa clé : l'en-tête, et ce qui la précède.
#[derive(Clone, Copy, Debug)]
pub(crate) struct Scheme {
    pub header: &'static str,
    pub prefix: &'static str,
}

/// Une requête : sa méthode, son chemin sous la base, sa requête, ses
/// en-têtes de plus et son corps.
#[derive(Clone, Debug)]
pub(crate) struct Ask {
    pub method: Method,
    pub path: String,
    pub query: Vec<(&'static str, String)>,
    pub headers: Vec<(&'static str, String)>,
    pub body: Option<Value>,
}

impl Ask {
    /// `GET path`.
    pub(crate) fn get(path: impl Into<String>) -> Self {
        Self {
            method: Method::GET,
            path: path.into(),
            query: Vec::new(),
            headers: Vec::new(),
            body: None,
        }
    }

    /// `method path`, `body` en JSON.
    pub(crate) fn json(method: Method, path: impl Into<String>, body: Value) -> Self {
        Self {
            body: Some(body),
            method,
            ..Self::get(path)
        }
    }
}

/// L'API d'un service : son client, son adresse de base et sa façon de
/// lire la clé.
pub(crate) struct Rest {
    pub web: Arc<Web>,
    pub base: String,
    pub scheme: Scheme,
}

impl Rest {
    /// `ask` avec `key` ; la réponse, quel que soit son statut. Une base
    /// en clair n'est admise que vers le poste : une clé ne traverse
    /// jamais le réseau en clair.
    pub(crate) async fn send(&self, key: &SecretString, ask: Ask) -> Result<Answer, Fault> {
        if !self.base.starts_with("https://") && !plain(&self.base) {
            return Err(Fault::Refused("le service se joint en https".into()));
        }
        let address = format!("{}{}", self.base, ask.path);
        // Sans requête, l'adresse ne prend pas de « ? » final.
        let url = if ask.query.is_empty() {
            Url::parse(&address)
        } else {
            Url::parse_with_params(&address, &ask.query)
        };
        let url = url.map_err(|error| Fault::Refused(format!("adresse : {error}")))?;
        let value = format!("{}{}", self.scheme.prefix, key.expose_secret());
        self.web
            .send(|client| {
                let mut request = client
                    .request(ask.method, url)
                    .header(self.scheme.header, value);
                for (name, value) in ask.headers {
                    request = request.header(name, value);
                }
                match ask.body {
                    Some(body) => request
                        .header(reqwest::header::CONTENT_TYPE, "application/json")
                        .body(body.to_string()),
                    None => request,
                }
            })
            .await
    }
}

/// Le corps de `answer` lu en `T`.
pub(crate) fn read<T: DeserializeOwned>(answer: &Answer) -> Result<T, Fault> {
    serde_json::from_slice(&answer.body).map_err(|error| Fault::Unreadable(error.to_string()))
}

/// `answer`, s'il dit un succès ; ce que son statut dit sinon, et pour un
/// refus la raison que `said` lit dans son corps.
pub(crate) fn judge(answer: Answer, said: fn(&Value) -> Option<String>) -> Result<Answer, Fault> {
    match answer.status {
        200..=299 => Ok(answer),
        401 => Err(Fault::KeyRefused),
        429 => Err(Fault::Throttled),
        code @ 500.. => Err(Fault::Down(code)),
        code => {
            let body: Value = serde_json::from_slice(&answer.body).unwrap_or_default();
            match said(&body).filter(|reason| !reason.is_empty()) {
                Some(reason) => Err(Fault::Refused(reason)),
                None => Err(Fault::Status(code)),
            }
        }
    }
}
