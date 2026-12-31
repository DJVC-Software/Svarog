//! La redirection locale du consentement (SV-497) : Google renvoie le
//! navigateur vers `http://127.0.0.1:<port>`, où Svarog écoute le temps
//! d'un consentement, et lit le code dans l'adresse. Seul le poste peut
//! s'y connecter ; le `state` tiré au hasard écarte une page qui
//! tenterait d'y glisser un autre code.

use std::time::Duration;

use reqwest::Url;
use tokio::io::{AsyncReadExt, AsyncWriteExt};
use tokio::net::{TcpListener, TcpStream};

use crate::connector::Fault;

/// Ce qu'un consentement a pour être donné.
const WAIT: Duration = Duration::from_secs(300);

/// Ce que l'onglet du navigateur montre une fois revenu.
const SHOWN: &str = "<!doctype html><meta charset=utf-8><title>Svarog</title><p>C'est fait : tu peux fermer cet onglet et revenir à Svarog.</p>";

/// La porte ouverte sur le poste, et l'adresse de redirection qu'elle
/// sert.
pub(super) struct Door {
    listener: TcpListener,
    pub redirect: String,
}

/// Ouvre la porte, sur un port libre.
pub(super) async fn open() -> Result<Door, Fault> {
    let listener = TcpListener::bind("127.0.0.1:0")
        .await
        .map_err(|error| Fault::Unreachable(format!("redirection locale : {error}")))?;
    let port = listener
        .local_addr()
        .map_err(|error| Fault::Unreachable(format!("redirection locale : {error}")))?
        .port();
    Ok(Door {
        listener,
        redirect: format!("http://127.0.0.1:{port}"),
    })
}

impl Door {
    /// Le code que Google rend avec `state` ; ce qui l'a empêché.
    pub(super) async fn code(self, state: &str) -> Result<String, Fault> {
        let waited = tokio::time::timeout(WAIT, async {
            loop {
                let (stream, _) = self
                    .listener
                    .accept()
                    .await
                    .map_err(|error| Fault::Unreachable(error.to_string()))?;
                if let Some(said) = answer(stream, state).await {
                    return said;
                }
            }
        });
        waited.await.unwrap_or_else(|_| {
            Err(Fault::Refused(
                "aucun accord donné dans le navigateur en 5 minutes".into(),
            ))
        })
    }
}

/// Ce que la requête de `stream` dit, si elle vient de Google : le code,
/// ou le refus. Une autre requête (l'icône de la page) est ignorée.
async fn answer(mut stream: TcpStream, state: &str) -> Option<Result<String, Fault>> {
    let mut head = vec![0_u8; 8 * 1024];
    let read = stream.read(&mut head).await.ok()?;
    let head = String::from_utf8_lossy(&head[..read]).into_owned();
    let path = head.lines().next()?.split(' ').nth(1)?;
    let url = Url::parse(&format!("http://127.0.0.1{path}")).ok()?;
    let said = |name: &str| {
        url.query_pairs()
            .find(|(key, _)| key == name)
            .map(|(_, value)| value.into_owned())
    };
    let reply = format!(
        "HTTP/1.1 200 OK\r\ncontent-type: text/html; charset=utf-8\r\ncontent-length: {}\r\nconnection: close\r\n\r\n{SHOWN}",
        SHOWN.len()
    );
    let _sent = stream.write_all(reply.as_bytes()).await;
    if said("state").as_deref() != Some(state) {
        return None;
    }
    if let Some(error) = said("error") {
        let why = if error == "access_denied" {
            "tu as refusé l'accès".to_owned()
        } else {
            error
        };
        return Some(Err(Fault::Refused(why)));
    }
    said("code").map(Ok)
}
