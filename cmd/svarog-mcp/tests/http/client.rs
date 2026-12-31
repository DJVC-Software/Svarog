//! Ce qu'un client MCP envoie sur HTTP, et ce qu'il lit de la réponse ; la
//! session qui enchaîne ses requêtes est dans `session.rs`.
//!
//! Une réponse à une requête arrive en flux SSE : les lignes `data:` sont
//! lues jusqu'à celle qui porte la réponse, et le reste du flux n'est pas
//! attendu — sauf par une session qui garde sa connexion
//! (`Session::keep_connection`), qui lit chaque flux jusqu'au bout pour la
//! reprendre.

use std::io::{self, BufRead, BufReader};
use std::sync::Arc;
use std::time::Duration;

use reqwest::Method;
use reqwest::blocking::{Client, Response};
use serde_json::{Value, json};

use crate::{Outcome, TIMEOUT};

/// La version du protocole que les sessions négocient : celle d'avant
/// 2026-07-28, qui a encore des sessions.
pub const SESSION_PROTOCOL: &str = "2025-06-18";

/// Une réponse HTTP, lue en entier ou jusqu'à la réponse JSON-RPC.
pub struct Reply {
    pub status: u16,
    pub session: Option<String>,
    pub message: Option<Value>,
}

/// Un client HTTP sans mandataire : une variable `HTTP_PROXY` du poste ne
/// doit pas détourner une requête vers la boucle locale.
///
/// Sa pile TLS n'a aucune racine : rien ne part en `https`, mais `reqwest`
/// tiré sans fournisseur en exige une pour se construire. `patience` borne
/// toute la requête, corps compris.
pub fn client(patience: Duration) -> Outcome<Client> {
    let crypto = Arc::new(rustls::crypto::ring::default_provider());
    let tls = rustls::ClientConfig::builder_with_provider(crypto)
        .with_safe_default_protocol_versions()?
        .with_root_certificates(rustls::RootCertStore::empty())
        .with_no_client_auth();
    Ok(Client::builder()
        .tls_backend_preconfigured(tls)
        .no_proxy()
        .timeout(patience)
        .build()?)
}

/// `POST` de `body` à `url` avec les en-têtes d'un client MCP, et `extra`
/// par-dessus.
pub fn post(url: &str, extra: &[(&str, &str)], body: &Value) -> Outcome<Reply> {
    post_within(url, extra, body, TIMEOUT)
}

/// Le même `POST`, abandonné au bout de `patience`.
pub fn post_within(
    url: &str,
    extra: &[(&str, &str)],
    body: &Value,
    patience: Duration,
) -> Outcome<Reply> {
    read(sent(&client(patience)?, url, extra, body)?, Rest::Left)
}

/// Ce qu'on fait du reste d'une réponse, une fois lue la réponse JSON-RPC.
#[derive(Clone, Copy)]
pub enum Rest {
    /// Laissé : la connexion se ferme avec lui.
    Left,
    /// Lu jusqu'au bout : la connexion revient au client qui l'a ouverte.
    Read,
}

/// `POST` de `body` à `url` par `client`, avec les en-têtes d'un client
/// MCP et `extra` par-dessus.
pub fn sent(client: &Client, url: &str, extra: &[(&str, &str)], body: &Value) -> Outcome<Response> {
    let mut request = client
        .post(url)
        .header("accept", "application/json, text/event-stream")
        .header("content-type", "application/json")
        .body(serde_json::to_vec(body)?);
    for (name, value) in extra {
        request = request.header(*name, *value);
    }
    Ok(request.send()?)
}

/// Le statut d'une requête préliminaire `OPTIONS` à `url`, avec `extra` :
/// celle qu'un navigateur envoie avant un `POST` d'une autre origine.
pub fn options(url: &str, extra: &[(&str, &str)]) -> Outcome<u16> {
    let mut request = client(TIMEOUT)?.request(Method::OPTIONS, url);
    for (name, value) in extra {
        request = request.header(*name, *value);
    }
    Ok(request.send()?.status().as_u16())
}

/// Ce que `response` porte : son statut, sa session, sa réponse JSON-RPC ;
/// son reste lu ou laissé selon `rest`.
pub fn read(mut response: Response, rest: Rest) -> Outcome<Reply> {
    let status = response.status().as_u16();
    let session = response
        .headers()
        .get("mcp-session-id")
        .and_then(|value| value.to_str().ok())
        .map(str::to_owned);
    let is_stream = response
        .headers()
        .get("content-type")
        .and_then(|value| value.to_str().ok())
        .is_some_and(|kind| kind.starts_with("text/event-stream"));
    let message = if is_stream {
        answer(response, rest)?
    } else {
        if let Rest::Read = rest {
            io::copy(&mut response, &mut io::sink())?;
        }
        None
    };
    Ok(Reply {
        status,
        session,
        message,
    })
}

/// La première ligne `data:` d'un flux SSE qui porte une réponse
/// JSON-RPC ; les notifications et l'amorce vide sont sautées.
fn answer(response: Response, rest: Rest) -> Outcome<Option<Value>> {
    let mut stream = BufReader::new(response);
    let mut found = None;
    for line in (&mut stream).lines() {
        let line = line?;
        let Some(data) = line.strip_prefix("data:").map(str::trim) else {
            continue;
        };
        if data.is_empty() {
            continue;
        }
        let message: Value = serde_json::from_str(data)?;
        if message.get("id").is_some() {
            found = Some(message);
            break;
        }
    }
    if let Rest::Read = rest {
        io::copy(&mut stream, &mut io::sink())?;
    }
    Ok(found)
}

/// Le corps d'un `initialize`.
pub fn initialize(id: u64) -> Value {
    json!({
        "jsonrpc": "2.0",
        "id": id,
        "method": "initialize",
        "params": {
            "protocolVersion": SESSION_PROTOCOL,
            "capabilities": {},
            "clientInfo": { "name": "svarog-mcp-http-test", "version": "0" }
        }
    })
}
