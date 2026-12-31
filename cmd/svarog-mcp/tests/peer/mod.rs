//! Le binaire en conversation : chaque requête attend sa réponse avant la
//! suivante, et tout ce qu'il écrit — stdout comme stderr — est gardé
//! pour être fouillé.
//!
//! Le client de `client/mod.rs` n'y suffit pas : il ne pose aucune
//! variable d'environnement et laisse stderr au terminal. Celui-ci n'est
//! inclus que par `speech.rs` et `elevenlabs.rs`, qui l'utilisent chacun
//! en entier.
//!
//! Attendre chaque réponse n'est pas une politesse : les appels d'outil
//! sont servis en parallèle, et un `speech_synthesize` parti avant la fin
//! de `project_new` serait refusé pour une autre raison que celle qu'on
//! mesure.

use std::error::Error as StdError;
use std::io::{self, BufRead, BufReader, Read, Write};
use std::path::Path;
use std::process::{Child, ChildStdin, Command, Stdio};
use std::sync::mpsc::{self, Receiver};
use std::thread::{self, JoinHandle};
use std::time::Duration;

use serde_json::{Value, json};

/// Au-delà, le serveur ne répond pas : l'épreuve échoue au lieu de pendre.
const REPLY_TIMEOUT: Duration = Duration::from_secs(10);

/// Les variables de la parole : retirées de l'environnement du serveur
/// avant que l'épreuve ne pose les siennes.
///
/// Et `REQUEST_METHOD` : posée, elle fait passer le client HTTP des
/// adaptateurs pour un script CGI, qui ignore alors tout mandataire
/// (`hyper-util`, `proxy/matcher.rs`). Une épreuve qui pose un mandataire
/// pour que rien ne sorte doit pouvoir compter qu'il sera lu.
const SPEECH_VARIABLES: [&str; 5] = [
    "ELEVENLABS_API_KEY",
    "GOOGLE_TTS_API_KEY",
    "SVAROG_TTS",
    "SVAROG_OFFLINE",
    "REQUEST_METHOD",
];

/// Le binaire lancé, et ce qu'il a déjà écrit sur stdout.
pub struct Peer {
    child: Child,
    stdin: ChildStdin,
    lines: Receiver<io::Result<String>>,
    stderr: JoinHandle<io::Result<Vec<u8>>>,
    stdout: Vec<String>,
    next_id: u64,
}

impl Peer {
    /// Le binaire sous `env`, borné à `dir`, les variables de la parole
    /// retirées d'abord — celui qui lance la suite peut en avoir une —, le
    /// journal en `debug` : une clé qu'une ligne de journal recopierait
    /// doit se voir.
    pub fn spawn(dir: &Path, env: &[(&str, &str)]) -> Result<Self, Box<dyn StdError>> {
        let mut command = Command::new(env!("CARGO_BIN_EXE_svarog-mcp"));
        for variable in SPEECH_VARIABLES {
            command.env_remove(variable);
        }
        let mut child = command
            .args(["--root", &dir.to_string_lossy()])
            .env("SVAROG_CACHE_DIR", dir.join("cache"))
            .env("RUST_LOG", "debug")
            .envs(env.iter().copied())
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .stderr(Stdio::piped())
            .spawn()?;
        let stdin = child.stdin.take().ok_or("stdin du serveur absent")?;
        let stdout = child.stdout.take().ok_or("stdout du serveur absent")?;
        let stderr = child.stderr.take().ok_or("stderr du serveur absent")?;
        Ok(Self {
            child,
            stdin,
            lines: lines_of(stdout),
            stderr: drained(stderr),
            stdout: Vec::new(),
            next_id: 1,
        })
    }

    /// `initialize`, puis la notification qui la clôt.
    pub fn open_session(&mut self) -> Result<(), Box<dyn StdError>> {
        let params = json!({
            "protocolVersion": "2025-06-18",
            "capabilities": {},
            "clientInfo": { "name": "svarog-mcp-test", "version": "0" },
        });
        self.ask("initialize", &params)?;
        let initialized = json!({ "jsonrpc": "2.0", "method": "notifications/initialized" });
        writeln!(self.stdin, "{initialized}")?;
        Ok(())
    }

    /// Le résultat de l'outil `name`.
    pub fn tool(&mut self, name: &str, arguments: &Value) -> Result<Value, Box<dyn StdError>> {
        let reply = self.ask(
            "tools/call",
            &json!({ "name": name, "arguments": arguments }),
        )?;
        Ok(reply["result"].clone())
    }

    /// stdin fermé, le serveur sorti : tout ce qu'il a écrit, stdout puis
    /// stderr.
    pub fn finish(mut self) -> Result<String, Box<dyn StdError>> {
        drop(self.stdin);
        self.child.wait()?;
        for line in &self.lines {
            self.stdout.push(line?);
        }
        let stderr = self
            .stderr
            .join()
            .map_err(|_| "lecture de stderr interrompue")??;
        let stderr = String::from_utf8_lossy(&stderr);
        Ok(format!("{}\n{stderr}", self.stdout.join("\n")))
    }

    /// `method`, et la réponse qui porte son identifiant.
    fn ask(&mut self, method: &str, params: &Value) -> Result<Value, Box<dyn StdError>> {
        let id = self.next_id;
        self.next_id += 1;
        let request = json!({ "jsonrpc": "2.0", "id": id, "method": method, "params": params });
        writeln!(self.stdin, "{request}")?;
        loop {
            let line = self.lines.recv_timeout(REPLY_TIMEOUT)??;
            self.stdout.push(line.clone());
            let message: Value = serde_json::from_str(&line)?;
            if message["id"] == json!(id) {
                return Ok(message);
            }
        }
    }
}

/// Les lignes de stdout, lues sur un fil : pour attendre avec un délai.
/// Une ligne illisible arrive en erreur, et l'épreuve tombe : sautée, elle
/// aurait pu porter ce que l'épreuve cherche.
fn lines_of(stdout: impl Read + Send + 'static) -> Receiver<io::Result<String>> {
    let (sender, lines) = mpsc::channel();
    thread::spawn(move || {
        for line in BufReader::new(stdout).lines() {
            if sender.send(line).is_err() {
                break;
            }
        }
    });
    lines
}

/// stderr lu à part et jusqu'au bout : un tube plein bloquerait le serveur.
/// En octets : une séquence invalide ne doit pas vider ce que l'épreuve
/// fouille.
fn drained(stderr: impl Read + Send + 'static) -> JoinHandle<io::Result<Vec<u8>>> {
    thread::spawn(move || {
        let mut bytes = Vec::new();
        BufReader::new(stderr).read_to_end(&mut bytes)?;
        Ok(bytes)
    })
}
