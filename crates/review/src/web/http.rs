//! Une requête partie, et sa réponse lue jusqu'à la borne. Le jugement du
//! statut revient à chaque réseau : Mastodon et Google ne disent pas un
//! quota de la même façon.

use std::time::Duration;

use reqwest::{Client, RequestBuilder, Response};

use crate::buffer::envelope::MAX_REPLY;
use crate::buffer::https::client;
use crate::connector::Fault;

/// Ce qu'une requête ordinaire attend sa réponse entière ; un envoi de
/// vidéo se donne le sien.
const TIMEOUT: Duration = Duration::from_secs(30);

/// Le client https des réseaux ouverts.
#[derive(Debug)]
pub struct Web {
    /// Le client, ou ce qui l'a empêché de se construire : chaque requête
    /// rend alors la raison, comme un réseau injoignable.
    client: Result<Client, String>,
}

impl Web {
    /// Le client, sa pile TLS assemblée.
    #[must_use]
    pub fn new() -> Self {
        Self {
            client: client(TIMEOUT),
        }
    }
}

impl Default for Web {
    fn default() -> Self {
        Self::new()
    }
}

/// Une réponse : son statut, son renvoi (`Location`, que l'envoi
/// résumable de `YouTube` rend) et son corps.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub(crate) struct Answer {
    pub status: u16,
    pub location: Option<String>,
    pub body: Vec<u8>,
}

/// Ce que [`Web::send`] rend.
pub(crate) type Sent = Result<Answer, Fault>;

impl Web {
    /// Construit la requête par `build` sur le client, l'envoie et lit sa
    /// réponse, quel que soit son statut.
    pub(crate) async fn send(&self, build: impl FnOnce(&Client) -> RequestBuilder) -> Sent {
        let client = self
            .client
            .as_ref()
            .map_err(|reason| Fault::Unreachable(reason.clone()))?;
        let response = build(client).send().await.map_err(unreachable)?;
        let status = response.status().as_u16();
        let location = response
            .headers()
            .get(reqwest::header::LOCATION)
            .and_then(|value| value.to_str().ok())
            .map(str::to_owned);
        let body = read(response).await?;
        Ok(Answer {
            status,
            location,
            body,
        })
    }
}

/// Une erreur du client, sans l'URL qui pourrait porter un jeton.
fn unreachable(error: reqwest::Error) -> Fault {
    Fault::Unreachable(error.without_url().to_string())
}

/// Le corps de `response`, lu morceau par morceau jusqu'à la borne.
async fn read(mut response: Response) -> Result<Vec<u8>, Fault> {
    let mut body = Vec::new();
    while let Some(chunk) = response.chunk().await.map_err(unreachable)? {
        if body.len() + chunk.len() > MAX_REPLY {
            return Err(Fault::Unreadable("réponse trop longue".into()));
        }
        body.extend_from_slice(&chunk);
    }
    Ok(body)
}

/// Vrai si `address` peut partir en clair : seulement vers le poste
/// lui-même, où une épreuve écoute. Un jeton ne traverse jamais le
/// réseau en clair.
pub(crate) fn plain(address: &str) -> bool {
    let rest = address.strip_prefix("http://").unwrap_or_default();
    let host = rest.split(['/', ':']).next().unwrap_or_default();
    matches!(host, "127.0.0.1" | "localhost")
}
