//! L'agent de l'épreuve : il parle au binaire comme un client MCP, par
//! `tools/call` seulement, et ne connaît de la timeline que ce que les
//! réponses lui rendent.

use std::error::Error as StdError;
use std::path::Path;
use std::thread;
use std::time::{Duration, Instant};

use serde_json::{Value, json};

use crate::client::{Server, initialize_request};
use crate::machine::{HEIGHT, WIDTH};

/// Le pas entre deux `render_status`.
const POLL: Duration = Duration::from_millis(100);

/// Au-delà, le rendu de 3 s ne finira plus : c'est un échec, pas une
/// attente de plus.
const RENDER_DEADLINE: Duration = Duration::from_secs(120);

/// Le calque de l'épreuve : un mot court, en gros corps, blanc opaque,
/// visible de 1 s à 2 s sur un clip de 3 s. Ni ancre ni position : les
/// défauts publiés, ancre `center` et centre de l'image, sont ceux que
/// `main.rs` mesure par le centre du bloc dessiné.
const TITLE: &str = "SVAROG";

/// Le binaire, une session ouverte, et le prochain identifiant de requête.
pub struct Agent {
    server: Server,
    next: u64,
}

impl Agent {
    /// Le binaire lancé sous la racine `root`, session initialisée.
    pub fn start(root: &Path) -> Result<Self, Box<dyn StdError>> {
        let mut server = Server::spawn_with(&["--root", &written(root)], &[])?;
        server.send(&initialize_request(1, "2025-06-18"))?;
        server.next_message()?;
        server.send(&json!({ "jsonrpc": "2.0", "method": "notifications/initialized" }))?;
        Ok(Self { server, next: 2 })
    }

    /// Appelle l'outil `name` et rend son contenu structuré.
    ///
    /// # Errors
    ///
    /// Un refus (`isError`), avec le refus entier : l'épreuve ne monte
    /// rien sur un appel qui n'a pas porté.
    pub fn call(&mut self, name: &str, arguments: &Value) -> Result<Value, Box<dyn StdError>> {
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
        let result = &reply["result"];
        if result["isError"] == json!(true) || result.get("structuredContent").is_none() {
            return Err(format!("{name} refusé : {reply}").into());
        }
        Ok(result["structuredContent"].clone())
    }

    /// Un projet sous `root`, le fond `fond.mp4` importé et posé de 0 à
    /// 3 s sur une piste vidéo.
    pub fn montage(&mut self, root: &Path) -> Result<(), Box<dyn StdError>> {
        self.call(
            "project_new",
            &json!({
                "path": written(&root.join("titre.svarog")),
                "name": "Titre",
                "frame_rate": "25/1",
                "resolution": { "width": WIDTH, "height": HEIGHT },
            }),
        )?;
        let media = self.call(
            "media_import",
            &json!({ "path": written(&root.join("fond.mp4")) }),
        )?;
        let media_id = media["media_id"].clone();
        let video = self.track("video", "V1")?;
        self.call(
            "timeline_edit",
            &json!({
                "op": "insert", "track_id": video, "at": "0/1",
                "source": { "media_id": media_id, "start": "0/1", "duration": "3/1" },
            }),
        )?;
        Ok(())
    }

    /// Une piste texte, et le calque [`TITLE`] posé par `text_layer_edit`
    /// dans la police `family`. Rend l'identifiant du calque.
    pub fn title(&mut self, family: &str) -> Result<String, Box<dyn StdError>> {
        let titles = self.track("text", "Titres")?;
        let created = self.call(
            "text_layer_edit",
            &json!({
                "op": "create",
                "track_id": titles,
                "range": { "start": "1/1", "duration": "1/1" },
                "content": TITLE,
                "style": {
                    "font_family": family, "size_px": 160,
                    "color": "#ffffffff", "align": "center",
                },
            }),
        )?;
        only(&created, "created_layer_ids")
    }

    /// Une piste neuve de nature `kind` ; rend son identifiant.
    fn track(&mut self, kind: &str, name: &str) -> Result<String, Box<dyn StdError>> {
        let added = self.call(
            "timeline_edit",
            &json!({ "op": "add_track", "kind": kind, "name": name }),
        )?;
        only(&added, "created_track_ids")
    }

    /// Rend la timeline dans `output` par `render_start`, et attend par
    /// `render_status` qu'il soit fini.
    ///
    /// # Errors
    ///
    /// Un rendu `failed` ou `cancelled`, avec son objet entier ; au-delà
    /// de [`RENDER_DEADLINE`], un rendu qui ne finit pas.
    pub fn render(&mut self, output: &Path) -> Result<(), Box<dyn StdError>> {
        let started = self.call(
            "render_start",
            &json!({ "output": written(output), "preset": "youtube_1080p" }),
        )?;
        let id = started["render_id"].clone();
        let deadline = Instant::now() + RENDER_DEADLINE;
        loop {
            let page = self.call("render_status", &json!({ "render_id": id }))?;
            let render = &page["renders"][0];
            match render["status"].as_str() {
                Some("done") => return Ok(()),
                Some("queued" | "running") if Instant::now() < deadline => thread::sleep(POLL),
                _ => return Err(format!("rendu {id} : {render}").into()),
            }
        }
    }

    /// Ferme stdin, comme un client qui s'en va : le binaire sort en 0,
    /// sans rien écrire de plus sur stdout.
    pub fn end(mut self) -> Result<(), Box<dyn StdError>> {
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

/// L'unique identifiant de la liste `field` d'une réponse.
fn only(response: &Value, field: &str) -> Result<String, Box<dyn StdError>> {
    match response[field].as_array().map(Vec::as_slice) {
        Some([Value::String(id)]) => Ok(id.clone()),
        _ => Err(format!("{field} : un seul identifiant attendu : {response}").into()),
    }
}

/// Le chemin, tel qu'un paramètre d'outil le porte.
fn written(path: &Path) -> String {
    path.to_string_lossy().into_owned()
}
