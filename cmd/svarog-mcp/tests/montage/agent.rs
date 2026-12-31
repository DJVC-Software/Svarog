//! L'agent de l'épreuve : il parle au binaire par `tools/call` seulement,
//! et compte ce que chaque appel lui coûte.
//!
//! Un appel compte une requête et sa réponse, en octets du JSON compact :
//! c'est ce qui passe sur le transport, et à peu près ce que l'agent lit
//! et écrit en tokens. La poignée de main d'`initialize` n'est pas
//! comptée : elle est la même pour les deux montages.

use std::error::Error as StdError;
use std::path::Path;

use serde_json::{Value, json};

use crate::client::{Server, initialize_request};

/// Ce qu'un montage a coûté.
#[derive(Debug, Default, Clone, Copy, PartialEq, Eq)]
pub struct Cost {
    /// Appels d'outils.
    pub calls: usize,
    /// Octets envoyés au serveur.
    pub sent: usize,
    /// Octets reçus du serveur.
    pub received: usize,
}

/// Le binaire, une session ouverte, et ce qu'elle a coûté.
pub struct Agent {
    server: Server,
    next: u64,
    /// Ce que les appels ont coûté jusqu'ici.
    pub cost: Cost,
    /// Les outils appelés, dans l'ordre : ce que l'épisode entier compare
    /// à sa recette.
    pub log: Vec<String>,
}

impl Agent {
    /// Le binaire lancé sous la racine `root`, session initialisée.
    pub fn start(root: &Path) -> Result<Self, Box<dyn StdError>> {
        Self::started(root, &[])
    }

    /// Le binaire lancé sous `root`, ses données sous `root/donnees` : la
    /// bibliothèque de bruitages que `add_sfx` remplit (SV-476) est celle
    /// de l'épreuve, pas celle du poste.
    pub fn start_apart(root: &Path) -> Result<Self, Box<dyn StdError>> {
        Self::started(root, &[("SVAROG_DATA_DIR", &root.join("donnees"))])
    }

    fn started(root: &Path, vars: &[(&str, &Path)]) -> Result<Self, Box<dyn StdError>> {
        let root = root.to_str().ok_or("racine hors UTF-8")?;
        let mut server = Server::spawn_with(&["--root", root], vars)?;
        server.send(&initialize_request(1, "2025-06-18"))?;
        server.next_message()?;
        server.send(&json!({ "jsonrpc": "2.0", "method": "notifications/initialized" }))?;
        Ok(Self {
            server,
            next: 2,
            cost: Cost::default(),
            log: Vec::new(),
        })
    }

    /// Appelle l'outil `name` et rend son contenu structuré, compté.
    ///
    /// # Errors
    ///
    /// Un refus, avec la réponse entière : l'épreuve ne monte rien sur un
    /// appel qui n'a pas porté.
    pub fn call(&mut self, name: &str, arguments: &Value) -> Result<Value, Box<dyn StdError>> {
        self.attempt(name, arguments)?
            .map_err(|refused| format!("{name} refusé : {refused}").into())
    }

    /// Appelle l'outil `name`, compté : son contenu structuré, ou celui de
    /// son refus, que l'agent lit pour choisir la suite.
    ///
    /// # Errors
    ///
    /// Une réponse qui n'est pas celle de l'appel.
    pub fn attempt(
        &mut self,
        name: &str,
        arguments: &Value,
    ) -> Result<Result<Value, Value>, Box<dyn StdError>> {
        let id = self.next;
        self.next += 1;
        let request = json!({
            "jsonrpc": "2.0", "id": id, "method": "tools/call",
            "params": { "name": name, "arguments": arguments },
        });
        self.server.send(&request)?;
        let reply = self.server.next_message()?;
        self.cost.calls += 1;
        self.cost.sent += serde_json::to_string(&request)?.len();
        self.cost.received += serde_json::to_string(&reply)?.len();
        self.log.push(name.to_owned());
        if reply["id"] != json!(id) {
            return Err(format!("{name} : réponse d'un autre appel : {reply}").into());
        }
        let result = &reply["result"];
        let content = result["structuredContent"].clone();
        if result["isError"] == json!(true) || result.is_null() {
            return Ok(Err(if result.is_null() { reply } else { content }));
        }
        Ok(Ok(content))
    }

    /// Ferme la session : le serveur sort, et rien n'est resté sur stdout.
    pub fn end(mut self) -> Result<(), Box<dyn StdError>> {
        let status = self.server.close()?;
        if !status.success() {
            return Err(format!("le serveur sort en {status}").into());
        }
        let left = self.server.drain()?;
        if !left.is_empty() {
            return Err(format!("stdout après la fin : {left:?}").into());
        }
        Ok(())
    }
}
