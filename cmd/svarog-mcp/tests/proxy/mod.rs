//! Un mandataire HTTP mort, sur la boucle locale : ce qu'un client qui
//! honore `HTTPS_PROXY` joint à la place du service, et qui ne relaie rien.
//!
//! Pour un hôte `https`, un client qui passe par un mandataire commence par
//! `CONNECT hôte:443` : celui-ci lit cet en-tête, le retient, répond 403 et
//! ferme. Aucun tunnel ne s'ouvre, donc aucune requête chiffrée — clé
//! comprise — ne part, et rien ne sort de la machine. Ce qu'il a retenu dit
//! si le serveur a tenté de joindre un service, et lequel.
//!
//! Que le client des adaptateurs distants honore ces variables a été relevé
//! sur la boucle locale seule, sans rien joindre au-dehors : les épreuves de
//! `svarog-speech` sur leur serveur factice tombent en `Unreachable`
//! (« tcp connect error ») dès que `HTTP_PROXY` vise un port fermé. Le
//! client ne fixe aucun mandataire lui-même (`speech/http/transport.rs`),
//! et `reqwest` lit alors l'environnement.

use std::io::{self, Read, Write};
use std::net::{SocketAddr, TcpListener, TcpStream};
use std::sync::{Arc, Mutex, PoisonError};
use std::thread;
use std::time::Duration;

/// Ce qu'un en-tête de requête pèse au plus : au-delà, il est coupé.
const HEAD: usize = 8 * 1024;

/// Ce que le mandataire attend un en-tête qui n'arrive pas.
const PATIENCE: Duration = Duration::from_secs(5);

/// Le mandataire, et les en-têtes qu'il a reçus.
pub struct DeadProxy {
    address: SocketAddr,
    heard: Arc<Mutex<Vec<String>>>,
}

impl DeadProxy {
    /// Un mandataire sur un port libre de la boucle locale, servi par un
    /// fil à lui jusqu'à la fin du processus d'épreuve.
    pub fn start() -> io::Result<Self> {
        let listener = TcpListener::bind("127.0.0.1:0")?;
        let address = listener.local_addr()?;
        let heard = Arc::new(Mutex::new(Vec::new()));
        let kept = Arc::clone(&heard);
        thread::spawn(move || {
            for stream in listener.incoming().flatten() {
                // Une connexion qui se coupe en route n'a rien à dire au
                // mandataire : la suivante est servie.
                let _ = answer(stream, &kept);
            }
        });
        Ok(Self { address, heard })
    }

    /// L'adresse à mettre dans `HTTPS_PROXY`.
    pub fn url(&self) -> String {
        format!("http://{}", self.address)
    }

    /// Les en-têtes reçus jusqu'ici, dans l'ordre.
    pub fn heard(&self) -> Vec<String> {
        self.heard
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .clone()
    }
}

/// L'en-tête de `stream` retenu, puis un refus, puis la fermeture.
fn answer(mut stream: TcpStream, heard: &Mutex<Vec<String>>) -> io::Result<()> {
    stream.set_read_timeout(Some(PATIENCE))?;
    let mut request = Vec::new();
    let mut chunk = [0_u8; 512];
    while request.len() < HEAD && !request.windows(4).any(|window| window == b"\r\n\r\n") {
        let count = stream.read(&mut chunk)?;
        if count == 0 {
            break;
        }
        request.extend_from_slice(&chunk[..count]);
    }
    // Retenu avant de répondre : quand le client lit le refus, l'en-tête
    // est déjà là pour l'épreuve.
    heard
        .lock()
        .unwrap_or_else(PoisonError::into_inner)
        .push(String::from_utf8_lossy(&request).into_owned());
    stream.write_all(b"HTTP/1.1 403 Forbidden\r\nContent-Length: 0\r\nConnection: close\r\n\r\n")
}
