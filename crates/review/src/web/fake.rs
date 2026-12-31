//! Le faux serveur HTTP des épreuves (SV-497) : il écoute sur le poste,
//! rejoue pour chaque route les réponses documentées du réseau qu'on lui
//! donne, et retient ce qu'il a reçu. Aucun appel ne sort du poste.

use std::collections::VecDeque;
use std::sync::{Arc, Mutex};

use tokio::io::{AsyncReadExt, AsyncWriteExt};
use tokio::net::{TcpListener, TcpStream};

/// Une réponse à rejouer.
#[derive(Clone, Debug)]
pub(crate) struct Canned {
    pub status: u16,
    pub headers: Vec<(String, String)>,
    pub body: String,
}

/// `status` et `body`, en JSON.
pub(crate) fn json(status: u16, body: &str) -> Canned {
    Canned {
        status,
        headers: vec![("content-type".into(), "application/json".into())],
        body: body.to_owned(),
    }
}

/// Une requête reçue.
#[derive(Clone, Debug, Default)]
pub(crate) struct Heard {
    pub method: String,
    /// Le chemin, requête comprise.
    pub path: String,
    /// Les en-têtes, leur nom en minuscules.
    pub headers: Vec<(String, String)>,
    pub body: Vec<u8>,
}

impl Heard {
    /// La valeur de l'en-tête `name`.
    pub(crate) fn header(&self, name: &str) -> Option<&str> {
        let found = self.headers.iter().find(|(named, _)| named == name);
        found.map(|(_, value)| value.as_str())
    }
}

/// Une route : la méthode, le début du chemin, et ses réponses dans
/// l'ordre ; la dernière se rejoue.
type Route = (String, String, VecDeque<Canned>);

#[derive(Default)]
struct State {
    routes: Vec<Route>,
    heard: Vec<Heard>,
}

/// Le faux serveur.
#[derive(Clone)]
pub(crate) struct Fake {
    pub address: String,
    state: Arc<Mutex<State>>,
}

impl Fake {
    /// Un serveur qui écoute sur un port libre du poste.
    pub(crate) async fn start() -> std::io::Result<Self> {
        let listener = TcpListener::bind("127.0.0.1:0").await?;
        let address = format!("http://{}", listener.local_addr()?);
        let state = Arc::new(Mutex::new(State::default()));
        let shared = Arc::clone(&state);
        tokio::spawn(async move {
            while let Ok((stream, _)) = listener.accept().await {
                tokio::spawn(serve(stream, Arc::clone(&shared)));
            }
        });
        Ok(Self { address, state })
    }

    /// Répond `replies`, dans l'ordre, à `method` sur un chemin qui
    /// commence par `path`. Une route ajoutée plus tard l'emporte : une
    /// épreuve remplace ainsi la réponse d'usage.
    pub(crate) fn route(&self, method: &str, path: &str, replies: Vec<Canned>) {
        if let Ok(mut state) = self.state.lock() {
            state
                .routes
                .push((method.into(), path.into(), replies.into()));
        }
    }

    /// Les requêtes reçues, dans l'ordre.
    pub(crate) fn heard(&self) -> Vec<Heard> {
        self.state
            .lock()
            .map(|state| state.heard.clone())
            .unwrap_or_default()
    }
}

/// Lit une requête de `stream`, la retient et y répond.
async fn serve(mut stream: TcpStream, state: Arc<Mutex<State>>) {
    let Some(heard) = Box::pin(receive(&mut stream)).await else {
        return;
    };
    let canned = state.lock().ok().map(|mut state| {
        state.heard.push(heard.clone());
        answer(&mut state.routes, &heard)
    });
    let canned = canned.unwrap_or_else(|| json(500, "{}"));
    let lines = canned
        .headers
        .iter()
        .map(|(name, value)| format!("{name}: {value}\r\n"));
    let preamble = format!(
        "HTTP/1.1 {} X\r\ncontent-length: {}\r\nconnection: close\r\n{}\r\n",
        canned.status,
        canned.body.len(),
        lines.collect::<String>()
    );
    let _sent = stream.write_all(preamble.as_bytes()).await;
    let _sent = stream.write_all(canned.body.as_bytes()).await;
    let _closed = stream.shutdown().await;
}

/// La réponse de la dernière route qui va à `heard` ; 404 sinon.
fn answer(routes: &mut [Route], heard: &Heard) -> Canned {
    let found = routes
        .iter_mut()
        .rev()
        .find(|(method, path, _)| *method == heard.method && heard.path.starts_with(path.as_str()));
    match found {
        Some((_, _, replies)) if replies.len() > 1 => {
            replies.pop_front().unwrap_or_else(|| json(500, "{}"))
        }
        Some((_, _, replies)) => replies.front().cloned().unwrap_or_else(|| json(500, "{}")),
        None => json(404, r#"{"error":"Record not found"}"#),
    }
}

/// La ligne et les en-têtes de `head` : la méthode et le chemin, puis
/// chaque en-tête, son nom en minuscules.
fn parse(head: &str) -> Option<Heard> {
    let mut lines = head.split("\r\n");
    let mut first = lines.next()?.split(' ');
    let (method, path) = (first.next()?.to_owned(), first.next()?.to_owned());
    let headers = lines
        .filter_map(|line| line.split_once(':'))
        .map(|(name, value)| (name.trim().to_ascii_lowercase(), value.trim().to_owned()))
        .collect();
    Some(Heard {
        method,
        path,
        headers,
        body: Vec::new(),
    })
}

/// La requête que `stream` porte : sa ligne, ses en-têtes, son corps.
async fn receive(stream: &mut TcpStream) -> Option<Heard> {
    let mut bytes = Vec::new();
    let mut buffer = vec![0_u8; 64 * 1024];
    let end = loop {
        let read = stream.read(&mut buffer).await.ok()?;
        if read == 0 {
            return None;
        }
        bytes.extend_from_slice(&buffer[..read]);
        if let Some(end) = bytes.windows(4).position(|window| window == b"\r\n\r\n") {
            break end;
        }
    };
    let mut heard = parse(&String::from_utf8_lossy(&bytes[..end]))?;
    heard.body = bytes[end + 4..].to_vec();
    let length: usize = heard
        .header("content-length")
        .and_then(|value| value.parse().ok())
        .unwrap_or(0);
    while heard.body.len() < length {
        let read = stream.read(&mut buffer).await.ok()?;
        if read == 0 {
            break;
        }
        heard.body.extend_from_slice(&buffer[..read]);
    }
    Some(heard)
}
