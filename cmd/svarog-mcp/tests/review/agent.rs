//! La session de l'agent du banc (`contention.rs`) : un client gardé d'un
//! appel à l'autre, comme un client MCP le garde. La session brute des
//! épreuves du transport (`http/session.rs`) construit un client à chaque
//! requête tant qu'elle ne garde pas sa connexion, et ce coût, le même
//! dans les deux colonnes du banc, y noierait ce que la fenêtre retarde.

use std::io::{BufRead, BufReader};
use std::sync::Arc;

use reqwest::blocking::{Client, Response};
use serde_json::{Value, json};

use super::client::{SESSION_PROTOCOL, initialize};
use super::{Outcome, PATIENCE};

/// La session de l'agent : un client, gardé d'un appel à l'autre.
pub struct Agent {
    client: Client,
    url: String,
    session: String,
    next: u64,
}

impl Agent {
    /// `initialize`, puis `notifications/initialized`.
    pub fn open(url: &str) -> Outcome<Self> {
        let mut agent = Self {
            client: client()?,
            url: url.to_owned(),
            session: String::new(),
            next: 1,
        };
        let opened = agent.post(&initialize(0))?;
        let session = opened.headers().get("mcp-session-id");
        let session = session.and_then(|value| value.to_str().ok());
        session
            .ok_or("Mcp-Session-Id absent")?
            .clone_into(&mut agent.session);
        answer(opened)?;
        agent.post(&json!({ "jsonrpc": "2.0", "method": "notifications/initialized" }))?;
        Ok(agent)
    }

    /// Le contenu structuré d'un appel de `name` qui aboutit ; un refus
    /// est une erreur qui le montre.
    pub fn done(&mut self, name: &str, arguments: &Value) -> Outcome<Value> {
        let id = self.next;
        self.next += 1;
        let request = json!({
            "jsonrpc": "2.0", "id": id, "method": "tools/call",
            "params": { "name": name, "arguments": arguments },
        });
        let message = answer(self.post(&request)?)?;
        let result = &message["result"];
        if result.is_null() || result["isError"] == json!(true) {
            return Err(format!("{name} : {message}").into());
        }
        Ok(result["structuredContent"].clone())
    }

    fn post(&self, body: &Value) -> Outcome<Response> {
        let mut request = self
            .client
            .post(&self.url)
            .header("accept", "application/json, text/event-stream")
            .header("content-type", "application/json")
            .header("mcp-protocol-version", SESSION_PROTOCOL)
            .body(serde_json::to_vec(body)?);
        if !self.session.is_empty() {
            request = request.header("mcp-session-id", &self.session);
        }
        Ok(request.send()?)
    }
}

/// Sans mandataire, et la pile TLS que reqwest exige pour se construire,
/// sans racine : rien ne part en https (`http/client.rs`).
fn client() -> Outcome<Client> {
    let crypto = Arc::new(rustls::crypto::ring::default_provider());
    let tls = rustls::ClientConfig::builder_with_provider(crypto)
        .with_safe_default_protocol_versions()?
        .with_root_certificates(rustls::RootCertStore::empty())
        .with_no_client_auth();
    Ok(Client::builder()
        .tls_backend_preconfigured(tls)
        .no_proxy()
        .timeout(PATIENCE)
        .build()?)
}

/// La réponse JSON-RPC de `response` : son corps, ou la première ligne
/// `data:` de son flux SSE qui porte un identifiant.
fn answer(response: Response) -> Outcome<Value> {
    let kind = response.headers().get("content-type");
    let stream = kind
        .and_then(|kind| kind.to_str().ok())
        .is_some_and(|kind| kind.starts_with("text/event-stream"));
    if !stream {
        return Ok(response.json()?);
    }
    for line in BufReader::new(response).lines() {
        let line = line?;
        let data = line.strip_prefix("data:").map_or("", str::trim);
        if data.is_empty() {
            continue;
        }
        let message: Value = serde_json::from_str(data)?;
        if message.get("id").is_some() {
            return Ok(message);
        }
    }
    Err("flux fini sans réponse".into())
}
