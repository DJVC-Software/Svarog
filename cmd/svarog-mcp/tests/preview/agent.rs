//! L'agent de l'épreuve : il parle au binaire comme un client MCP, par
//! `tools/call` seulement, et ne connaît du projet que ce que les réponses
//! lui rendent.

use std::error::Error as StdError;
use std::path::Path;

use base64::Engine;
use base64::engine::general_purpose::STANDARD;
use serde_json::{Value, json};

use crate::client::{Server, initialize_request};

/// Ce que rend une étape d'épreuve.
pub type Outcome<T> = Result<T, Box<dyn StdError>>;

/// Le binaire, une session ouverte, et le prochain identifiant de requête.
pub struct Agent {
    server: Server,
    next: u64,
}

/// Une image reçue : ce que l'objet de réponse en dit, ses octets, et le
/// type que son bloc annonce.
pub struct Image {
    /// L'objet de réponse.
    pub report: Value,
    /// Les octets du bloc image, décodés du base64.
    pub bytes: Vec<u8>,
    /// Le `mimeType` du bloc.
    pub mime: String,
}

impl Agent {
    /// Le binaire lancé sous la racine `root`, session initialisée.
    pub fn start(root: &Path) -> Outcome<Self> {
        let mut server = Server::spawn_with(&["--root", &written(root)], &[])?;
        server.send(&initialize_request(1, "2025-06-18"))?;
        server.next_message()?;
        server.send(&json!({ "jsonrpc": "2.0", "method": "notifications/initialized" }))?;
        Ok(Self { server, next: 2 })
    }

    /// Le résultat entier de l'outil `name` : refusé ou non.
    pub fn result(&mut self, name: &str, arguments: &Value) -> Outcome<Value> {
        let id = self.next;
        self.next += 1;
        self.server.send(&json!({
            "jsonrpc": "2.0", "id": id, "method": "tools/call",
            "params": { "name": name, "arguments": arguments },
        }))?;
        let reply = self.server.next_message()?;
        if reply["id"] != json!(id) {
            return Err(format!("{name} : réponse à une autre requête que {id} : {reply}").into());
        }
        Ok(reply["result"].clone())
    }

    /// L'objet de réponse d'un appel qui a porté.
    ///
    /// # Errors
    ///
    /// Un refus, avec le refus entier.
    pub fn done(&mut self, name: &str, arguments: &Value) -> Outcome<Value> {
        let result = self.result(name, arguments)?;
        if result["isError"] == json!(true) || result.get("structuredContent").is_none() {
            return Err(format!("{name} refusé : {result}").into());
        }
        Ok(result["structuredContent"].clone())
    }

    /// Le code d'un appel refusé.
    ///
    /// # Errors
    ///
    /// Un appel qui a porté : l'épreuve attendait un refus.
    pub fn refused(&mut self, name: &str, arguments: &Value) -> Outcome<String> {
        let result = self.result(name, arguments)?;
        if result["isError"] != json!(true) {
            return Err(format!("{name} a porté, un refus était attendu : {result}").into());
        }
        result["structuredContent"]["code"]
            .as_str()
            .map(str::to_owned)
            .ok_or_else(|| format!("{name} : refus sans code : {result}").into())
    }

    /// L'image que `preview` rend pour `arguments`.
    pub fn preview(&mut self, arguments: &Value) -> Outcome<Image> {
        let result = self.result("preview", arguments)?;
        if result["isError"] == json!(true) {
            return Err(format!("preview refusé : {result}").into());
        }
        let blocks = result["content"].as_array().ok_or("contenu absent")?;
        let block = blocks
            .iter()
            .find(|block| block["type"] == "image")
            .ok_or_else(|| format!("aucun bloc image : {result}"))?;
        let data = block["data"].as_str().ok_or("bloc image sans données")?;
        Ok(Image {
            report: result["structuredContent"].clone(),
            bytes: STANDARD.decode(data)?,
            mime: block["mimeType"].as_str().unwrap_or_default().to_owned(),
        })
    }

    /// Un projet 1920 × 1080 à 25 i/s ouvert sous `root`, sans média.
    pub fn project(&mut self, root: &Path) -> Outcome<()> {
        self.done(
            "project_new",
            &json!({
                "path": written(&root.join("apercu.svarog")),
                "name": "Aperçu",
                "frame_rate": "25/1",
                "resolution": { "width": 1920, "height": 1080 },
            }),
        )?;
        Ok(())
    }

    /// `media` importé dans le projet ouvert ; son identifiant.
    pub fn import(&mut self, media: &Path) -> Outcome<String> {
        let imported = self.done("media_import", &json!({ "path": written(media) }))?;
        let media_id = imported["media_id"].as_str().ok_or("media_id absent")?;
        Ok(media_id.to_owned())
    }

    /// Un projet 1920 × 1080 à 25 i/s sous `root`, `media` importé et posé
    /// de 0 à `seconds` sur une piste vidéo. Rend l'identifiant du média.
    pub fn montage(&mut self, root: &Path, media: &Path, seconds: u32) -> Outcome<String> {
        self.project(root)?;
        let media_id = self.import(media)?;
        let added = self.done(
            "timeline_edit",
            &json!({ "op": "add_track", "kind": "video", "name": "V1" }),
        )?;
        let track = added["created_track_ids"][0]
            .as_str()
            .ok_or("piste absente")?;
        let source =
            json!({ "media_id": media_id, "start": "0/1", "duration": format!("{seconds}/1") });
        self.done(
            "timeline_edit",
            &json!({ "op": "insert", "track_id": track, "at": "0/1", "source": source }),
        )?;
        Ok(media_id)
    }

    /// Ferme stdin, comme un client qui s'en va : le binaire sort en 0,
    /// sans rien écrire de plus sur stdout.
    pub fn end(mut self) -> Outcome<()> {
        let status = self.server.close()?;
        if !status.success() {
            return Err(format!("le serveur sort en {status}").into());
        }
        let left = self.server.drain()?;
        if !left.is_empty() {
            return Err(format!("stdout après la dernière réponse : {left:?}").into());
        }
        Ok(())
    }
}

/// Le chemin, tel qu'un paramètre d'outil le porte.
pub fn written(path: &Path) -> String {
    path.to_string_lossy().into_owned()
}
