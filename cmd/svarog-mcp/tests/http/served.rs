//! Le binaire servi en HTTP sur la boucle locale, et ce qu'il écrit.
//!
//! Le serveur écoute sur le port 0 : l'adresse que l'OS a liée se lit dans
//! son journal, sur stderr, en JSON. Tout ce que stderr porte est gardé,
//! pour qu'une épreuve y cherche ce qui ne doit pas y être.

use std::fs;
use std::io::{BufRead, BufReader};
use std::net::SocketAddr;
use std::path::{Path, PathBuf};
use std::process::{Child, Command, Stdio};
use std::sync::mpsc::{self, Receiver};
use std::sync::{Arc, Mutex, PoisonError};
use std::thread;

use serde_json::Value;

use crate::session::Session;
use crate::{Outcome, TIMEOUT};

/// Un répertoire à soi sous la cible, vide : la racine d'un serveur.
pub fn site(test: &str) -> Outcome<PathBuf> {
    let dir =
        Path::new(env!("CARGO_TARGET_TMPDIR")).join(format!("http-{test}-{}", std::process::id()));
    // Le reste d'une exécution interrompue : rien à en garder.
    let _ = fs::remove_dir_all(&dir);
    fs::create_dir_all(&dir)?;
    Ok(dir)
}

/// Le binaire en `--http` sur la boucle locale, et ce qu'il a écrit sur
/// stderr.
pub struct Served {
    child: Child,
    address: SocketAddr,
    log: Arc<Mutex<Vec<String>>>,
}

impl Served {
    /// Le binaire sous `root`, l'environnement `env` posé après qu'en a été
    /// retiré le jeton que le lanceur de la suite aurait pu avoir.
    pub fn start(root: &Path, env: &[(&str, &str)]) -> Outcome<Self> {
        let mut child = Command::new(env!("CARGO_BIN_EXE_svarog-mcp"))
            .args(["--http", "127.0.0.1:0", "--root", &root.to_string_lossy()])
            .env_remove("SVAROG_MCP_TOKEN")
            .env("SVAROG_CACHE_DIR", root.join("cache"))
            .env("SVAROG_LOG_FORMAT", "json")
            .envs(env.iter().copied())
            .stdin(Stdio::null())
            .stdout(Stdio::null())
            .stderr(Stdio::piped())
            .spawn()?;
        let stderr = child.stderr.take().ok_or("stderr du serveur absent")?;
        let log = Arc::new(Mutex::new(Vec::new()));
        let lines = kept(stderr, Arc::clone(&log));
        let address = match listening(&lines) {
            Ok(address) => address,
            Err(error) => {
                // Un serveur qui n'a pas démarré ne doit pas survivre à
                // l'épreuve qui l'attendait.
                let _ = child.kill();
                return Err(error);
            }
        };
        Ok(Self {
            child,
            address,
            log,
        })
    }

    /// L'adresse liée.
    pub const fn address(&self) -> SocketAddr {
        self.address
    }

    /// L'URL de `path` sur ce serveur.
    pub fn url(&self, path: &str) -> String {
        format!("http://{}{path}", self.address)
    }

    /// Une session ouverte, sans jeton.
    pub fn session(&self) -> Outcome<Session> {
        Session::open(&self.url("/mcp"), None)
    }

    /// Ce que stderr a porté jusqu'ici.
    pub fn log(&self) -> Vec<String> {
        self.log
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .clone()
    }
}

impl Drop for Served {
    fn drop(&mut self) {
        // Le serveur HTTP ne sort que tué ; un échec à le tuer veut dire
        // qu'il est déjà sorti.
        let _ = self.child.kill();
        let _ = self.child.wait();
    }
}

/// Les lignes de `stderr`, gardées dans `log` et rendues aussi au fil de
/// l'eau.
fn kept(
    stderr: impl std::io::Read + Send + 'static,
    log: Arc<Mutex<Vec<String>>>,
) -> Receiver<String> {
    let (sender, lines) = mpsc::channel();
    thread::spawn(move || {
        for line in BufReader::new(stderr).lines().map_while(Result::ok) {
            log.lock()
                .unwrap_or_else(PoisonError::into_inner)
                .push(line.clone());
            // Personne n'écoute plus une fois l'adresse lue ; la ligne
            // reste gardée dans `log`.
            let _ = sender.send(line);
        }
    });
    lines
}

/// L'adresse de la ligne « serveur MCP démarré » du transport HTTP.
fn listening(lines: &Receiver<String>) -> Outcome<SocketAddr> {
    loop {
        let line = lines
            .recv_timeout(TIMEOUT)
            .map_err(|_| "le serveur n'a pas annoncé son adresse")?;
        let Ok(event) = serde_json::from_str::<Value>(&line) else {
            continue;
        };
        let fields = &event["fields"];
        if fields["message"] == "serveur MCP démarré" && fields["transport"] == "http" {
            let address = fields["address"].as_str().ok_or("adresse absente")?;
            return Ok(address.parse()?);
        }
    }
}
