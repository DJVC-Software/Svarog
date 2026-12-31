//! Les requêtes à l'API d'une instance Mastodon (documentation lue le
//! 25/12/2026 : <https://docs.joinmastodon.org/methods/>), le jeton en
//! `Authorization: Bearer`, et ce que leur statut dit : 401 un jeton
//! refusé, 429 le quota (300 requêtes par 5 minutes, 30 envois de média
//! par 30 minutes), 413 un fichier trop gros pour l'instance, et le
//! message `error` de l'entité `Error` pour le reste.

use std::sync::Arc;

use reqwest::Method;
use serde::Deserialize;
use serde::de::DeserializeOwned;

use super::key::Login;
use crate::connector::Fault;
use crate::web::{Answer, Web};

/// L'API d'une instance, par le client `web`.
pub(super) struct Api {
    pub web: Arc<Web>,
}

/// Une requête : sa méthode, son chemin sous l'instance, et son corps
/// avec son type, s'il en a un.
pub(super) struct Ask<'a> {
    pub method: Method,
    pub path: &'a str,
    pub body: Option<(Vec<u8>, String)>,
}

impl Ask<'_> {
    /// `GET path`.
    pub(super) const fn get(path: &str) -> Ask<'_> {
        Ask {
            method: Method::GET,
            path,
            body: None,
        }
    }
}

/// L'entité `Error` de Mastodon.
#[derive(Deserialize)]
struct Said {
    error: String,
}

impl Api {
    /// `ask` sur l'instance de `login` ; son statut et son corps lu en `T`.
    pub(super) async fn call<T: DeserializeOwned>(
        &self,
        login: &Login,
        ask: Ask<'_>,
    ) -> Result<(u16, T), Fault> {
        let url = format!("{}{}", login.base, ask.path);
        let answer = self
            .web
            .send(|client| {
                let request = client
                    .request(ask.method, url)
                    .bearer_auth(login.token.expose_secret());
                match ask.body {
                    Some((body, kind)) => request
                        .header(reqwest::header::CONTENT_TYPE, kind)
                        .body(body),
                    None => request,
                }
            })
            .await?;
        let answer = judge(answer)?;
        let read = serde_json::from_slice(&answer.body)
            .map_err(|error| Fault::Unreadable(error.to_string()))?;
        Ok((answer.status, read))
    }
}

/// `answer`, s'il dit un succès ; ce que son statut dit sinon.
pub(super) fn judge(answer: Answer) -> Result<Answer, Fault> {
    match answer.status {
        200..=299 => Ok(answer),
        401 => Err(Fault::KeyRefused),
        413 => Err(Fault::Refused(
            "fichier trop gros pour cette instance".into(),
        )),
        429 => Err(Fault::Throttled),
        code @ 500.. => Err(Fault::Down(code)),
        code => match serde_json::from_slice::<Said>(&answer.body) {
            Ok(said) => Err(Fault::Refused(said.error)),
            Err(_) => Err(Fault::Status(code)),
        },
    }
}
