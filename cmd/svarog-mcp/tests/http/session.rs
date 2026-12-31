//! Une session MCP sur HTTP, comme un client la mène : `initialize`,
//! l'en-tête `Mcp-Session-Id` rendu, puis `notifications/initialized` et
//! des requêtes qui le portent ; et le flux `GET` où le serveur lui écrit
//! hors de toute requête.

use std::time::Duration;

use reqwest::blocking::{Client, Response};
use serde_json::{Value, json};

use crate::client::{Rest, SESSION_PROTOCOL, client, initialize, post, read, sent};
use crate::{Outcome, TIMEOUT};

/// Une session MCP sur HTTP : son identifiant, le jeton qu'elle porte, et
/// le client qui garde sa connexion, si elle en garde une.
pub struct Session {
    url: String,
    id: String,
    token: Option<String>,
    next: u64,
    kept: Option<Client>,
}

impl Session {
    /// `initialize`, puis `notifications/initialized`.
    pub fn open(url: &str, token: Option<&str>) -> Outcome<Self> {
        let mut session = Self {
            url: url.to_owned(),
            id: String::new(),
            token: token.map(|token| format!("Bearer {token}")),
            next: 1,
            kept: None,
        };
        let reply = post(url, &session.headers(), &initialize(0))?;
        if reply.status != 200 {
            return Err(format!("initialize : HTTP {}", reply.status).into());
        }
        session.id = reply.session.ok_or("Mcp-Session-Id absent")?;
        let initialized = json!({ "jsonrpc": "2.0", "method": "notifications/initialized" });
        let reply = post(url, &session.headers(), &initialized)?;
        if reply.status != 202 {
            return Err(format!("notifications/initialized : HTTP {}", reply.status).into());
        }
        Ok(session)
    }

    /// L'identifiant que le serveur a donné à la session.
    pub fn id(&self) -> &str {
        &self.id
    }

    fn headers(&self) -> Vec<(&str, &str)> {
        let mut headers = vec![("mcp-protocol-version", SESSION_PROTOCOL)];
        if !self.id.is_empty() {
            headers.push(("mcp-session-id", self.id.as_str()));
        }
        if let Some(token) = &self.token {
            headers.push(("authorization", token.as_str()));
        }
        headers
    }

    /// Le flux SSE de la session, ouvert par `GET` et rendu sans être lu :
    /// celui qu'un client garde ouvert pour ce que le serveur lui envoie.
    pub fn listen(&self) -> Outcome<Response> {
        self.listen_for(TIMEOUT)
    }

    /// Le même flux, que le client coupe au bout de `patience`.
    pub fn listen_for(&self, patience: Duration) -> Outcome<Response> {
        let mut request = client(patience)?
            .get(&self.url)
            .header("accept", "text/event-stream");
        for (name, value) in self.headers() {
            request = request.header(name, value);
        }
        Ok(request.send()?)
    }

    /// Garde une connexion d'une requête à l'autre, au lieu d'en ouvrir
    /// une par requête : une épreuve qui enchaîne des milliers d'appels
    /// laisserait sinon autant de ports du poste en attente de fermeture,
    /// deux minutes chacun sous Windows.
    pub fn keep_connection(&mut self) -> Outcome<()> {
        self.kept = Some(client(TIMEOUT)?);
        Ok(())
    }

    /// La réponse JSON-RPC à `method`, son résultat ou son erreur.
    pub fn ask(&mut self, method: &str, params: &Value) -> Outcome<Value> {
        let id = self.next;
        self.next += 1;
        let request = json!({ "jsonrpc": "2.0", "id": id, "method": method, "params": params });
        let headers = self.headers();
        let reply = match &self.kept {
            Some(client) => read(sent(client, &self.url, &headers, &request)?, Rest::Read)?,
            None => post(&self.url, &headers, &request)?,
        };
        let message = reply
            .message
            .ok_or_else(|| format!("{method} : HTTP {}, aucune réponse", reply.status))?;
        if message["id"] != json!(id) {
            return Err(format!("{method} : réponse inattendue {message}").into());
        }
        Ok(message)
    }

    /// Le résultat de `tools/call` de `name`, tel que l'agent le lit.
    pub fn call(&mut self, name: &str, arguments: &Value) -> Outcome<Value> {
        let params = json!({ "name": name, "arguments": arguments });
        let message = self.ask("tools/call", &params)?;
        message
            .get("result")
            .cloned()
            .ok_or_else(|| format!("{name} : résultat absent : {message}").into())
    }

    /// L'objet d'un appel réussi ; un refus est une erreur qui le montre.
    pub fn done(&mut self, name: &str, arguments: &Value) -> Outcome<Value> {
        let result = self.call(name, arguments)?;
        if result["isError"] == json!(true) {
            return Err(format!("{name} refusé : {result}").into());
        }
        Ok(result["structuredContent"].clone())
    }
}
