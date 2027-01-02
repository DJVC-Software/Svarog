//! Un serveur MCP bouchon, au bout d'un tube en mémoire : il passe la
//! poignée de main, répond à chaque requête par ce que l'épreuve lui a
//! écrit, et note ce qu'il a reçu. Une épreuve d'écriture lui fait lire
//! aussi les requêtes déjà reçues ([`Seeing`]) : la relecture d'après une
//! écriture n'est pas celle d'avant.
//!
//! Chaque réponse est retenue [`HOLD`] avant de partir, et le bouchon lit
//! la requête suivante pendant ce temps : un client qui enverrait un appel
//! sans attendre la réponse du précédent aurait deux requêtes en vol à la
//! fois, et le bouchon le compte.
//!
//! L'épreuve lui fait aussi notifier un changement de ressource quand elle
//! le veut ([`Stub::notify`]), comme le serveur partagé le notifie à une
//! session abonnée : sur le même tube que les réponses, sans retenue.

use std::sync::mpsc::{self as std_mpsc, Receiver};
use std::sync::{Arc, Mutex, MutexGuard, PoisonError};
use std::time::Duration;

use serde_json::{Value, json};
use tokio::io::{AsyncBufReadExt, AsyncWriteExt, BufReader, DuplexStream, WriteHalf};
use tokio::runtime::Handle;
use tokio::sync::mpsc::{self, UnboundedReceiver, UnboundedSender, WeakUnboundedSender};

/// Le temps qu'une réponse est retenue.
const HOLD: Duration = Duration::from_millis(20);

/// Ce que le bouchon rend à une requête, par sa méthode et ses paramètres.
pub type Script = fn(&str, &Value) -> Reply;

/// Ce que le bouchon rend à une requête, sachant celles qu'il a reçues
/// avant elle, méthode et paramètres, dans l'ordre.
pub type Seeing = fn(&str, &Value, &[(String, Value)]) -> Reply;

/// Comment l'épreuve écrit les réponses du bouchon.
#[derive(Clone, Copy)]
pub enum Answers {
    /// Par chaque requête seule.
    Each(Script),
    /// Par chaque requête et celles reçues avant elle.
    Seeing(Seeing),
}

/// Une réponse JSON-RPC, ou aucune.
pub enum Reply {
    /// Le résultat de la requête.
    Result(Value),
    /// Une erreur de protocole : ce qu'un serveur rend à ce qu'il ne sait
    /// pas router.
    Error,
    /// L'erreur JSON-RPC que l'épreuve écrit, `code`, `message` et `data` :
    /// ce que le serveur rend à une lecture de ressource qu'il refuse.
    Rejected(Value),
    /// Rien : un serveur qui cesse de répondre sans mourir. La requête
    /// reste en vol, et le tube ouvert.
    Silent,
    /// Cette réponse, retenue ce temps-là au lieu de [`HOLD`] : un serveur
    /// vivant, qui travaille longtemps avant de répondre.
    Late(Duration, Box<Reply>),
    /// Ce résultat écrit tel quel, en texte JSON : l'ordre de ses clés
    /// arrive comme l'épreuve l'a écrit, ce qu'une `Value` ne garde pas
    /// (SV-549).
    Text(&'static str),
}

/// Comment le bouchon se conduit autour de la poignée de main.
#[derive(Clone, Copy, PartialEq, Eq)]
pub enum Mode {
    /// Il répond à tout, jusqu'à ce que le client ferme le tube.
    Serve,
    /// Il ferme le tube sur `initialize`, sans y répondre.
    CloseOnInitialize,
    /// Il passe la poignée de main, puis ferme le tube sans qu'aucun appel
    /// ne soit en vol.
    LeaveAfterInitialized,
}

/// Ce que le bouchon a vu.
#[derive(Default)]
pub struct Record {
    /// Chaque requête après `initialize` : sa méthode et ses paramètres.
    pub requests: Vec<(String, Value)>,
    in_flight: usize,
    /// Le plus de requêtes reçues à la fois sans que leur réponse soit
    /// partie.
    pub most_in_flight: usize,
}

/// Le bouchon, vu de l'épreuve.
pub struct Stub {
    record: Arc<Mutex<Record>>,
    /// Sonne quand le client a fermé le tube.
    pub closed: Receiver<()>,
    /// La file des lignes que le bouchon écrit, sans la retenir : un
    /// bouchon qui quitte le tube le ferme, notifications comprises.
    lines: WeakUnboundedSender<String>,
}

impl Stub {
    /// Ce que le bouchon a vu jusqu'ici.
    pub fn record(&self) -> MutexGuard<'_, Record> {
        lock(&self.record)
    }

    /// Notifie au client que la ressource `uri` a changé, comme le serveur
    /// partagé le notifie à une session abonnée (ADR 0017).
    pub fn notify(&self, uri: &str) {
        let notification = json!({
            "jsonrpc": "2.0",
            "method": "notifications/resources/updated",
            "params": { "uri": uri },
        });
        if let Some(lines) = self.lines.upgrade() {
            // Une file fermée est un bouchon qui a quitté le tube.
            let _ = lines.send(format!("{notification}\n"));
        }
    }
}

/// Sert `mode` et `answers` sur `far_end`, sur `runtime`.
pub fn serve(runtime: &Handle, far_end: DuplexStream, mode: Mode, answers: Answers) -> Stub {
    let record = Arc::new(Mutex::new(Record::default()));
    let (bell, closed) = std_mpsc::channel();
    let (out, queued) = mpsc::unbounded_channel();
    let lines = out.downgrade();
    let server = Server {
        record: Arc::clone(&record),
        mode,
        answers,
    };
    runtime.spawn(server.run(far_end, (out, queued), bell));
    Stub {
        record,
        closed,
        lines,
    }
}

struct Server {
    record: Arc<Mutex<Record>>,
    mode: Mode,
    answers: Answers,
}

/// La file des lignes que le bouchon écrit : ses deux bouts.
type Lines = (UnboundedSender<String>, UnboundedReceiver<String>);

impl Server {
    async fn run(self, far_end: DuplexStream, lines: Lines, bell: std_mpsc::Sender<()>) {
        let (read, write) = tokio::io::split(far_end);
        let (out, queued) = lines;
        tokio::spawn(write_lines(write, queued));
        let mut lines = BufReader::new(read).lines();
        while let Ok(Some(line)) = lines.next_line().await {
            let Ok(message) = serde_json::from_str::<Value>(&line) else {
                continue;
            };
            if !self.answer(&message, &out) {
                // Quitter lâche la lecture, et l'écriture une fois sa file
                // vidée : le client lit la fin du tube.
                return;
            }
        }
        // L'épreuve qui n'attend pas la fermeture a lâché son récepteur.
        let _ = bell.send(());
    }

    /// Répond à `message` ; `false` quand le bouchon quitte le tube.
    fn answer(&self, message: &Value, out: &UnboundedSender<String>) -> bool {
        let Some(method) = message["method"].as_str() else {
            // La réponse du client à une requête du serveur : aucune ici.
            return true;
        };
        let Some(id) = message.get("id") else {
            // Une notification ; celle qui clôt la poignée de main est le
            // moment où le bouchon qui part s'en va.
            return !(self.mode == Mode::LeaveAfterInitialized
                && method == "notifications/initialized");
        };
        if method != "initialize" {
            self.hold(message, out.clone());
            return true;
        }
        if self.mode == Mode::CloseOnInitialize {
            return false;
        }
        let reply = Reply::Result(initialized(&message["params"]));
        if let Some(line) = line(id, reply) {
            // Une file fermée est un bouchon qui s'arrête : l'épreuve est
            // finie.
            let _ = out.send(line);
        }
        true
    }

    /// Note la requête et y répond après [`HOLD`], ou le temps qu'une
    /// réponse [`Reply::Late`] dit, sans attendre pour lire la suivante.
    fn hold(&self, request: &Value, out: UnboundedSender<String>) {
        let id = request["id"].clone();
        let method = request["method"].as_str().unwrap_or_default().to_owned();
        let params = request.get("params").cloned().unwrap_or(Value::Null);
        let reply = {
            let mut record = lock(&self.record);
            let reply = match self.answers {
                Answers::Each(script) => script(&method, &params),
                Answers::Seeing(script) => script(&method, &params, &record.requests),
            };
            record.requests.push((method, params));
            record.in_flight += 1;
            record.most_in_flight = record.most_in_flight.max(record.in_flight);
            reply
        };
        let held = match &reply {
            Reply::Late(held, _) => *held,
            _ => HOLD,
        };
        let Some(line) = line(&id, reply) else {
            return;
        };
        let record = Arc::clone(&self.record);
        tokio::spawn(async move {
            tokio::time::sleep(held).await;
            // Décompté avant d'écrire : la requête suivante d'un client qui
            // attend sa réponse arrive forcément après.
            lock(&record).in_flight -= 1;
            // Une file fermée est un bouchon qui s'arrête.
            let _ = out.send(line);
        });
    }
}

fn lock(record: &Mutex<Record>) -> MutexGuard<'_, Record> {
    record.lock().unwrap_or_else(PoisonError::into_inner)
}

async fn write_lines(mut write: WriteHalf<DuplexStream>, mut queued: UnboundedReceiver<String>) {
    while let Some(line) = queued.recv().await {
        if write.write_all(line.as_bytes()).await.is_err() {
            return;
        }
    }
}

/// La réponse à `initialize` : la version que le client demande, les outils
/// et les ressources, à quoi s'abonner, comme `svarog-mcp` (ADR 0017).
fn initialized(params: &Value) -> Value {
    json!({
        "protocolVersion": params["protocolVersion"],
        "capabilities": { "resources": { "subscribe": true }, "tools": {} },
        "serverInfo": { "name": "bouchon", "version": "0" },
    })
}

/// La ligne qui répond à la requête `id` ; aucune pour [`Reply::Silent`].
fn line(id: &Value, reply: Reply) -> Option<String> {
    let message = match reply {
        Reply::Result(result) => json!({ "jsonrpc": "2.0", "id": id, "result": result }),
        Reply::Error => json!({
            "jsonrpc": "2.0",
            "id": id,
            "error": { "code": -32602, "message": "paramètres hors schéma" },
        }),
        Reply::Rejected(error) => json!({ "jsonrpc": "2.0", "id": id, "error": error }),
        Reply::Late(_, reply) => return line(id, *reply),
        Reply::Text(result) => {
            // Un message est une ligne : l'épreuve peut écrire le sien sur
            // plusieurs.
            let result = result.replace('\n', " ");
            return Some(format!(r#"{{"jsonrpc":"2.0","id":{id},"result":{result}}}"#) + "\n");
        }
        Reply::Silent => return None,
    };
    Some(format!("{message}\n"))
}
