//! Un `svarog-mcp` mené requête après requête comme Claude le mène : celui
//! qui écrit le projet que la fenêtre ouvrira ([`write_project`]), et
//! celui qui écrit dans le projet qu'elle montre ([`add_track`]). Le même
//! [`Author`] monte le projet de test (`montage.rs`) et relit, en seconde
//! session, ce que le serveur rend du projet que la fenêtre montre
//! (`oracle.rs`).
//!
//! Requête après requête, et non d'un bloc : rmcp traite chaque requête
//! dans une tâche à elle (`spawn_service_task`, `service.rs:1580` de rmcp
//! 3.3.0), si bien que deux requêtes écrites d'un coup n'ont pas d'ordre
//! garanti, et `timeline_edit` pourrait passer avant `project_new`.

use std::error::Error as StdError;
use std::fs::File;
use std::io::{self, BufRead, BufReader, Write};
use std::process::{Child, ChildStdin, Stdio};
use std::sync::mpsc::{self, Receiver};
use std::thread;
use std::time::{Duration, Instant};

use serde_json::{Value, json};

use super::{PATIENCE, Site};

/// Écrit en [`Site::project`] un projet « Vidéo de test » à deux pistes
/// vides : Image, en vidéo, puis Voix, en audio.
pub fn write_project(site: &Site) -> Result<(), Box<dyn StdError>> {
    let mut author = Author::start(site, "auteur.log")?;
    let path = site.project();
    author.call(
        "project_new",
        &json!({
            "path": path.to_str().ok_or("chemin hors UTF-8")?,
            "name": "Vidéo de test",
            "frame_rate": "25/1",
            "resolution": { "width": 1920, "height": 1080 },
        }),
    )?;
    for (kind, name) in [("video", "Image"), ("audio", "Voix")] {
        let track = json!({ "op": "add_track", "kind": kind, "name": name });
        author.call("timeline_edit", &track)?;
    }
    author.call("project_save", &json!({}))?;
    author.call("project_close", &json!({}))?;
    author.finish()
}

/// Ce que Claude fait du projet de [`Site::project`] pendant qu'une
/// fenêtre le montre : l'ouvrir, y poser la piste audio `name`, l'écrire,
/// le fermer. Une erreur si l'un de ces appels est refusé — `locked` si
/// quelqu'un d'autre tient le projet.
pub fn add_track(site: &Site, name: &str) -> Result<(), Box<dyn StdError>> {
    let mut claude = Author::start(site, &format!("claude-{name}.log"))?;
    let path = site.project();
    let path = path.to_str().ok_or("chemin hors UTF-8")?;
    claude.call("project_open", &json!({ "path": path }))?;
    let track = json!({ "op": "add_track", "kind": "audio", "name": name });
    claude.call("timeline_edit", &track)?;
    claude.call("project_save", &json!({}))?;
    claude.call("project_close", &json!({}))?;
    claude.finish()
}

/// Le serveur de l'auteur, son entrée, et ses lignes de sortie lues par un
/// fil, pour attendre avec délai.
pub struct Author {
    child: Child,
    stdin: ChildStdin,
    lines: Receiver<io::Result<String>>,
    last_id: u64,
}

impl Author {
    /// Un serveur lancé sur `site`, qui journalise dans `journal`, une
    /// fois la poignée de main passée.
    pub fn start(site: &Site, journal: &str) -> Result<Self, Box<dyn StdError>> {
        let mut author = Self::spawn(site, journal)?;
        author.request(
            "initialize",
            &json!({
                "protocolVersion": "2025-06-18",
                "capabilities": {},
                "clientInfo": { "name": "auteur", "version": "0" },
            }),
        )?;
        author.send(&json!({ "jsonrpc": "2.0", "method": "notifications/initialized" }))?;
        Ok(author)
    }

    fn spawn(site: &Site, journal: &str) -> Result<Self, Box<dyn StdError>> {
        let mut child = site
            .server()
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            // Un fichier, jamais un tube que personne ne lit (`client/child.rs`
            // de svarog-review).
            .stderr(File::create(site.dir.join(journal))?)
            .spawn()?;
        let stdin = child.stdin.take().ok_or("entrée du serveur absente")?;
        let stdout = child.stdout.take().ok_or("sortie du serveur absente")?;
        let (sender, lines) = mpsc::channel();
        thread::spawn(move || {
            for line in BufReader::new(stdout).lines() {
                if sender.send(line).is_err() {
                    break;
                }
            }
        });
        Ok(Self {
            child,
            stdin,
            lines,
            last_id: 0,
        })
    }

    fn send(&mut self, message: &Value) -> Result<(), Box<dyn StdError>> {
        writeln!(self.stdin, "{message}")?;
        Ok(self.stdin.flush()?)
    }

    /// Le résultat de la requête, une fois sa réponse lue ; les messages
    /// qui ne lui répondent pas sont passés.
    fn request(&mut self, method: &str, params: &Value) -> Result<Value, Box<dyn StdError>> {
        self.last_id += 1;
        let id = self.last_id;
        self.send(&json!({ "jsonrpc": "2.0", "id": id, "method": method, "params": params }))?;
        loop {
            let message: Value = serde_json::from_str(&self.lines.recv_timeout(PATIENCE)??)?;
            if message["id"] == id {
                let result = message
                    .get("result")
                    .ok_or(format!("{method} : {message}"))?;
                return Ok(result.clone());
            }
        }
    }

    /// Le résultat de l'outil `tool`, qu'il ait porté ou non.
    pub fn answer(&mut self, tool: &str, arguments: &Value) -> Result<Value, Box<dyn StdError>> {
        self.request(
            "tools/call",
            &json!({ "name": tool, "arguments": arguments }),
        )
    }

    /// Le contenu structuré de l'outil `tool` ; une erreur s'il refuse.
    pub fn call(&mut self, tool: &str, arguments: &Value) -> Result<Value, Box<dyn StdError>> {
        let result = self.answer(tool, arguments)?;
        if result["isError"] == true {
            return Err(format!("{tool} refusé : {result}").into());
        }
        Ok(result["structuredContent"].clone())
    }

    /// Ferme l'entrée, ce qui arrête le serveur, et attend sa sortie :
    /// l'épreuve ne lance la fenêtre qu'une fois l'auteur parti, et tue
    /// celui qui ne part pas au lieu de l'attendre sans fin.
    pub fn finish(self) -> Result<(), Box<dyn StdError>> {
        let Self {
            mut child, stdin, ..
        } = self;
        drop(stdin);
        let deadline = Instant::now() + PATIENCE;
        let status = loop {
            if let Some(status) = child.try_wait()? {
                break status;
            }
            if Instant::now() > deadline {
                child.kill()?;
                return Err("le serveur de l'auteur ne sort pas".into());
            }
            thread::sleep(Duration::from_millis(10));
        };
        if !status.success() {
            return Err(format!("serveur de l'auteur sorti par {status}").into());
        }
        Ok(())
    }
}
