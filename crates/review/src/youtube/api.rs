//! Les requêtes à Google pour `YouTube` (documentation lue le 25/12/2026 :
//! <https://developers.google.com/youtube/v3/docs>, et
//! <https://developers.google.com/identity/protocols/oauth2/native-app>),
//! le jeton d'accès en `Authorization: Bearer`, et ce que leur statut dit
//! : 401 un jeton refusé, 400 `invalid_grant` un consentement retiré ou
//! expiré, 403 `quotaExceeded` (et ses cousins) ou 429 le quota, 413 un
//! fichier trop gros, et le `message` de l'erreur Google pour le reste.

use std::time::Duration;

use reqwest::{Method, Url};
use serde::de::DeserializeOwned;
use serde_json::Value;
use svarog_platform::secret::SecretString;

use crate::connector::Fault;
use crate::web::{Answer, Web};

/// Ce qu'un morceau de vidéo attend sa réponse.
const LONG: Duration = Duration::from_secs(600);

/// Les adresses de Google ; les épreuves les mettent sur leur faux serveur.
#[derive(Clone, Debug)]
pub(crate) struct Google {
    /// La page de consentement.
    pub consent: String,
    /// L'échange et le rafraîchissement des jetons.
    pub token: String,
    /// L'API de données, `…/youtube/v3`.
    pub api: String,
    /// L'envoi des fichiers, `…/upload/youtube/v3`.
    pub upload: String,
}

impl Default for Google {
    fn default() -> Self {
        Self {
            consent: "https://accounts.google.com/o/oauth2/v2/auth".into(),
            token: "https://oauth2.googleapis.com/token".into(),
            api: "https://www.googleapis.com/youtube/v3".into(),
            upload: "https://www.googleapis.com/upload/youtube/v3".into(),
        }
    }
}

/// Une requête : sa méthode, son adresse, ses en-têtes, son corps et son
/// type ; `long` pour un envoi de fichier.
pub(super) struct Ask {
    pub method: Method,
    pub url: String,
    pub headers: Vec<(&'static str, String)>,
    pub body: Option<(Vec<u8>, String)>,
    pub long: bool,
}

impl Ask {
    /// `GET url`, avec `query`.
    pub(super) fn get(url: &str, query: &[(&str, &str)]) -> Result<Self, Fault> {
        let url = Url::parse_with_params(url, query)
            .map_err(|error| Fault::Refused(format!("adresse : {error}")))?;
        Ok(Self {
            method: Method::GET,
            url: url.into(),
            headers: Vec::new(),
            body: None,
            long: false,
        })
    }
}

/// Envoie `ask` par `web`, avec le jeton `access` s'il y en a un ; la
/// réponse, si elle dit un succès ou la suite d'un envoi (308).
pub(super) async fn call(
    web: &Web,
    access: Option<&SecretString>,
    ask: Ask,
) -> Result<Answer, Fault> {
    let answer = web
        .send(|client| {
            let mut request = client.request(ask.method, ask.url);
            if let Some(access) = access {
                request = request.bearer_auth(access.expose_secret());
            }
            for (name, value) in ask.headers {
                request = request.header(name, value);
            }
            if let Some((body, kind)) = ask.body {
                request = request
                    .header(reqwest::header::CONTENT_TYPE, kind)
                    .body(body);
            }
            if ask.long {
                request.timeout(LONG)
            } else {
                request
            }
        })
        .await?;
    judge(answer)
}

/// Le corps de `answer` lu en `T`.
pub(super) fn read<T: DeserializeOwned>(answer: &Answer) -> Result<T, Fault> {
    serde_json::from_slice(&answer.body).map_err(|error| Fault::Unreadable(error.to_string()))
}

/// `answer`, s'il dit un succès ou la suite d'un envoi ; ce que son
/// statut et son erreur disent sinon.
fn judge(answer: Answer) -> Result<Answer, Fault> {
    if (200..300).contains(&answer.status) || answer.status == 308 {
        return Ok(answer);
    }
    let said: Value = serde_json::from_slice(&answer.body).unwrap_or_default();
    let error = &said["error"];
    let reason = error["errors"][0]["reason"].as_str().unwrap_or_default();
    let quota = matches!(
        reason,
        "quotaExceeded" | "rateLimitExceeded" | "userRateLimitExceeded" | "uploadLimitExceeded"
    );
    match answer.status {
        401 => Err(Fault::KeyRefused),
        400 if error.as_str() == Some("invalid_grant") => Err(Fault::KeyRefused),
        429 => Err(Fault::Throttled),
        403 if quota => Err(Fault::Throttled),
        413 => Err(Fault::Refused("fichier trop gros pour YouTube".into())),
        code @ 500.. => Err(Fault::Down(code)),
        code => match error["message"]
            .as_str()
            .or_else(|| said["error_description"].as_str())
        {
            Some(message) => Err(Fault::Refused(message.to_owned())),
            None => Err(Fault::Status(code)),
        },
    }
}

/// `pairs` encodés comme un formulaire.
pub(super) fn form(pairs: &[(&str, &str)]) -> Vec<u8> {
    // L'encodeur de requête d'une adresse est celui d'un formulaire.
    Url::parse_with_params("http://form.invalid/", pairs)
        .ok()
        .and_then(|url| url.query().map(|query| query.as_bytes().to_vec()))
        .unwrap_or_default()
}
