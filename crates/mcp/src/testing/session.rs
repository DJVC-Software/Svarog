//! Une session JSON-RPC réelle : le serveur servi sur un tube en mémoire,
//! et de quoi lui poser des requêtes à la suite.
//!
//! `serve_directly` saute la poignée de main `initialize`, que le test du
//! binaire couvre déjà (SV-138). Ce que ces tests mesurent est ce qui
//! traverse le protocole — la liste publiée, le résultat d'un appel, la
//! forme d'un refus —, pas ce qu'une fonction appelée en direct rendrait.
//!
//! Depuis SV-152, une réponse n'est plus forcément la première ligne qui
//! arrive : un outil peut notifier avant de répondre. [`Session::ask`] lit
//! donc jusqu'à la ligne qui porte l'identifiant demandé et retient les
//! notifications croisées en chemin, que [`Session::notifications`] rend.
//! Sans cela une notification serait lue à la place de la réponse, et la
//! progression n'aurait aucun observable.
//!
//! Une notification qui ne répond à aucune requête (SV-276) s'attend par
//! [`Session::notified`], borné : une notification qui n'arrive pas fait
//! tomber l'épreuve, elle ne la suspend pas.

use std::error::Error as StdError;
use std::time::Duration;

use rmcp::RoleServer;
use rmcp::service::{RunningService, serve_directly};
use serde_json::{Value, json};
use tokio::io::{
    AsyncBufReadExt, AsyncWriteExt, BufReader, DuplexStream, Lines, ReadHalf, WriteHalf,
};

use crate::server::SvarogServer;

/// Le tube porte une requête et une réponse à la fois. Large : une réponse
/// d'outil tient en 64 Kio (ADR 0007) et son bloc texte la répète, et la
/// liste des outils porte tous leurs schémas.
const PIPE: usize = 512 * 1024;

/// Le tube d'une session qui ne lit pas : plus court qu'une notification
/// de ressource, si bien que le serveur bloque sur la première tant que
/// l'épreuve ne lit rien. Une réponse vide, `{"jsonrpc":"2.0","id":1,
/// "result":{}}`, y tient.
const NARROW: usize = 64;

/// Ce qu'une épreuve attend une notification avant de tomber.
const PATIENCE: Duration = Duration::from_secs(10);

/// Le serveur au bout d'un tube, et le compteur d'identifiants de requête.
pub(crate) struct Session {
    running: RunningService<RoleServer, SvarogServer>,
    write: WriteHalf<DuplexStream>,
    lines: Lines<BufReader<ReadHalf<DuplexStream>>>,
    next_id: u64,
    /// Ce que le serveur a envoyé sans qu'on le lui demande, dans l'ordre.
    notifications: Vec<Value>,
}

impl Session {
    /// Sert `server` sur un tube en mémoire.
    pub(crate) fn serve(server: SvarogServer) -> Self {
        Self::on(server, PIPE)
    }

    /// Sert `server` sur un tube trop court pour une notification : tant
    /// que l'épreuve ne lit pas, le serveur reste bloqué sur la première
    /// qu'il envoie à cette session.
    pub(crate) fn narrow(server: SvarogServer) -> Self {
        Self::on(server, NARROW)
    }

    fn on(server: SvarogServer, pipe: usize) -> Self {
        let (client, far_end) = tokio::io::duplex(pipe);
        let running = serve_directly(server, tokio::io::split(far_end), None);
        let (read, write) = tokio::io::split(client);
        Self {
            running,
            write,
            lines: BufReader::new(read).lines(),
            next_id: 1,
            notifications: Vec::new(),
        }
    }

    /// Les notifications reçues jusqu'ici, dans l'ordre d'arrivée.
    ///
    /// Une notification JSON-RPC n'a pas d'identifiant : c'est ce qui la
    /// distingue d'une réponse, et rien d'autre.
    pub(crate) fn notifications(&self) -> &[Value] {
        &self.notifications
    }

    /// La réponse JSON-RPC entière à `method`, pour ce qui se joue hors du
    /// résultat — un outil inconnu n'en a pas.
    ///
    /// # Errors
    ///
    /// Le tube, le JSON, ou une réponse dont l'identifiant n'est pas celui
    /// de la requête.
    pub(crate) async fn ask(
        &mut self,
        method: &str,
        params: Value,
    ) -> Result<Value, Box<dyn StdError>> {
        let id = self.send(method, params).await?;
        let message = self.next_reply().await?;
        if message["id"] != json!(id) {
            return Err(format!("réponse inattendue : {message}").into());
        }
        Ok(message)
    }

    /// Pose la requête `method` sans attendre sa réponse, et rend son
    /// identifiant : de quoi tenir deux requêtes en vol, et voir laquelle
    /// répond la première.
    ///
    /// # Errors
    ///
    /// Le tube ou le JSON.
    pub(crate) async fn send(
        &mut self,
        method: &str,
        params: Value,
    ) -> Result<u64, Box<dyn StdError>> {
        let id = self.next_id;
        self.next_id += 1;
        let request = json!({ "jsonrpc": "2.0", "id": id, "method": method, "params": params });
        let mut line = serde_json::to_vec(&request)?;
        line.push(b'\n');
        self.write.write_all(&line).await?;
        self.write.flush().await?;
        Ok(id)
    }

    /// La prochaine réponse, quelle que soit la requête qu'elle clôt ; les
    /// notifications croisées en chemin sont retenues.
    ///
    /// # Errors
    ///
    /// Le tube, le JSON, ou un serveur qui ferme sans répondre.
    pub(crate) async fn next_reply(&mut self) -> Result<Value, Box<dyn StdError>> {
        loop {
            let message = self.next_message().await?;
            // Sans identifiant, ce n'est pas une réponse : on la retient et
            // on continue d'attendre.
            if message.get("id").is_none() {
                self.notifications.push(message);
                continue;
            }
            return Ok(message);
        }
    }

    /// Lit jusqu'à ce que `count` notifications soient arrivées depuis
    /// l'ouverture de la session, au plus [`PATIENCE`].
    ///
    /// # Errors
    ///
    /// Le tube, le JSON, une réponse qu'aucune requête n'attendait, ou la
    /// patience épuisée.
    pub(crate) async fn notified(&mut self, count: usize) -> Result<(), Box<dyn StdError>> {
        let read = tokio::time::timeout(PATIENCE, self.notifications_up_to(count)).await;
        read.unwrap_or_else(|_| {
            let arrived = self.notifications.len();
            Err(format!("{arrived} notifications sur {count} au bout de {PATIENCE:?}").into())
        })
    }

    async fn notifications_up_to(&mut self, count: usize) -> Result<(), Box<dyn StdError>> {
        while self.notifications.len() < count {
            let message = self.next_message().await?;
            if message.get("id").is_some() {
                return Err(format!("réponse inattendue : {message}").into());
            }
            self.notifications.push(message);
        }
        Ok(())
    }

    async fn next_message(&mut self) -> Result<Value, Box<dyn StdError>> {
        let line = self
            .lines
            .next_line()
            .await?
            .ok_or("le serveur n'a rien répondu")?;
        Ok(serde_json::from_str(&line)?)
    }

    /// Le résultat d'un appel d'outil, tel que l'agent le lit.
    ///
    /// # Errors
    ///
    /// Celles d'[`Session::ask`], et une réponse sans résultat — une erreur
    /// de protocole, qui se lit par `ask`.
    pub(crate) async fn call(
        &mut self,
        name: &str,
        arguments: Value,
    ) -> Result<Value, Box<dyn StdError>> {
        let reply = self
            .ask(
                "tools/call",
                json!({ "name": name, "arguments": arguments }),
            )
            .await?;
        result(&reply)
    }

    /// Le résultat d'un appel dont les paramètres portent `_meta` — c'est
    /// là que vit le `progressToken` du client.
    ///
    /// Séparé de [`Session::call`] plutôt qu'optionnel : un `_meta` vide
    /// et pas de `_meta` du tout ne sont pas la même requête, et c'est
    /// exactement la différence qu'un test de la progression mesure.
    ///
    /// # Errors
    ///
    /// Celles de [`Session::call`].
    pub(crate) async fn call_with_meta(
        &mut self,
        name: &str,
        arguments: Value,
        meta: Value,
    ) -> Result<Value, Box<dyn StdError>> {
        let reply = self
            .ask(
                "tools/call",
                json!({ "name": name, "arguments": arguments, "_meta": meta }),
            )
            .await?;
        result(&reply)
    }

    /// Le résultat de `resources/read` sur `uri`. Un refus est une erreur
    /// de protocole, qui se lit par [`Session::ask`].
    ///
    /// # Errors
    ///
    /// Celles d'[`Session::ask`], et une réponse sans résultat.
    pub(crate) async fn resource(&mut self, uri: &str) -> Result<Value, Box<dyn StdError>> {
        let reply = self.ask("resources/read", json!({ "uri": uri })).await?;
        result(&reply)
    }

    /// Les outils publiés, tels que l'agent les lit.
    ///
    /// # Errors
    ///
    /// Celles d'[`Session::ask`], et une réponse sans liste.
    pub(crate) async fn tools(&mut self) -> Result<Vec<Value>, Box<dyn StdError>> {
        let reply = self.ask("tools/list", json!({})).await?;
        reply["result"]["tools"]
            .as_array()
            .cloned()
            .ok_or_else(|| format!("liste d'outils absente : {reply}").into())
    }

    /// Ferme la session ; le serveur s'arrête avec elle.
    ///
    /// # Errors
    ///
    /// Celle de l'arrêt du service.
    pub(crate) async fn end(self) -> Result<(), Box<dyn StdError>> {
        self.running.cancel().await?;
        Ok(())
    }
}

/// Le résultat d'une réponse : celle d'un appel d'outil, ou d'une lecture
/// de ressource.
fn result(reply: &Value) -> Result<Value, Box<dyn StdError>> {
    reply
        .get("result")
        .cloned()
        .ok_or_else(|| format!("résultat absent : {reply}").into())
}
