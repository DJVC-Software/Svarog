//! Le flux `GET` d'une session, lu comme un client MCP le lit (SV-276) :
//! les notifications qu'il porte, dans l'ordre d'arrivée (`notify.rs`).

use std::io::{BufRead, BufReader};
use std::sync::mpsc::{self, Receiver, RecvTimeoutError, TryRecvError};
use std::thread;
use std::time::Duration;

use reqwest::blocking::Response;
use serde_json::{Value, json};

use crate::{Outcome, TIMEOUT, TestResult};

/// L'adresse de la ressource du projet, écrite ici en toutes lettres.
pub const URI: &str = "svarog://project/current";

/// Ce qu'on attend une notification de trop avant de conclure qu'il n'y
/// en a pas.
pub const QUIET: Duration = Duration::from_secs(1);

/// Ce que le flux `GET` d'une session porte, lu sur un fil à lui : chaque
/// message, dans l'ordre d'arrivée. Une ligne `data:` qui n'est pas du
/// JSON arrive en chaîne, et ne passe pour aucune notification.
pub struct Feed {
    messages: Receiver<Value>,
}

impl Feed {
    pub fn of(stream: Response) -> Self {
        let (sender, messages) = mpsc::channel();
        thread::spawn(move || {
            for line in BufReader::new(stream).lines().map_while(Result::ok) {
                let Some(data) = line.strip_prefix("data:").map(str::trim) else {
                    continue;
                };
                // L'amorce que `rmcp` envoie à l'ouverture : vide.
                if data.is_empty() {
                    continue;
                }
                let message =
                    serde_json::from_str(data).unwrap_or_else(|_| Value::String(data.to_owned()));
                if sender.send(message).is_err() {
                    return;
                }
            }
        });
        Self { messages }
    }

    /// La prochaine notification, qui doit être celle de la ressource du
    /// projet.
    pub fn next(&self) -> Outcome<()> {
        let message = self
            .messages
            .recv_timeout(TIMEOUT)
            .map_err(|_| format!("aucune notification en {TIMEOUT:?}"))?;
        project(&message)
    }

    /// Exactement une notification : la prochaine, puis rien pendant
    /// [`QUIET`].
    pub fn once(&self) -> TestResult {
        self.next()?;
        match self.messages.recv_timeout(QUIET) {
            Err(RecvTimeoutError::Timeout) => Ok(()),
            Ok(more) => Err(format!("notification de trop : {more}").into()),
            Err(RecvTimeoutError::Disconnected) => Err("flux fermé".into()),
        }
    }

    /// Combien de notifications arrivent avant un silence de [`QUIET`].
    pub fn count(&self) -> Outcome<usize> {
        let mut count = 0;
        loop {
            match self.messages.recv_timeout(QUIET) {
                Ok(message) => project(&message)?,
                Err(RecvTimeoutError::Timeout) => return Ok(count),
                Err(RecvTimeoutError::Disconnected) => return Err("flux fermé".into()),
            }
            count += 1;
        }
    }

    /// Rien d'arrivé jusqu'ici.
    pub fn none(&self) -> TestResult {
        match self.messages.try_recv() {
            Err(TryRecvError::Empty) => Ok(()),
            Ok(more) => Err(format!("notification reçue : {more}").into()),
            Err(TryRecvError::Disconnected) => Err("flux fermé".into()),
        }
    }

    /// Oublie ce qui est arrivé jusqu'ici.
    pub fn drain(&self) {
        self.messages.try_iter().for_each(drop);
    }
}

/// Rien, si `message` est la notification de la ressource du projet.
fn project(message: &Value) -> Outcome<()> {
    let expected = json!({
        "jsonrpc": "2.0",
        "method": "notifications/resources/updated",
        "params": { "uri": URI },
    });
    if *message != expected {
        return Err(format!("autre chose qu'une notification du projet : {message}").into());
    }
    Ok(())
}
