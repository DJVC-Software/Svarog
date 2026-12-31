//! Un service simulé : un serveur HTTP/1.1 local, en clair, qui note
//! chaque requête et répond par ce que l'épreuve lui écrit. Une connexion
//! par requête, fermée après la réponse.

use std::collections::BTreeMap;
use std::sync::{Arc, Mutex, PoisonError};

use tokio::io::{AsyncReadExt, AsyncWriteExt};
use tokio::net::{TcpListener, TcpStream};
use tokio::runtime::Runtime;

/// Une requête reçue.
#[derive(Clone, Debug)]
pub(crate) struct Seen {
    pub method: String,
    /// Le chemin, requête comprise.
    pub path: String,
    /// Les en-têtes, noms en minuscules.
    pub headers: BTreeMap<String, String>,
    pub body: Vec<u8>,
}

impl Seen {
    /// Le corps, lu en JSON.
    pub(crate) fn json(&self) -> serde_json::Value {
        serde_json::from_slice(&self.body).unwrap_or_default()
    }
}

/// Ce que le service rend : statut, type, corps.
pub(crate) type Answer = (u16, &'static str, Vec<u8>);

/// Le service, vu de l'épreuve.
pub(crate) struct Web {
    /// Son adresse de base, `http://127.0.0.1:<port>`.
    pub base: String,
    seen: Arc<Mutex<Vec<Seen>>>,
}

impl Web {
    /// Un service sur `runtime` qui répond par `script`.
    pub(crate) fn start(runtime: &Runtime, script: fn(&Seen) -> Answer) -> std::io::Result<Self> {
        let listener = runtime.block_on(TcpListener::bind("127.0.0.1:0"))?;
        let base = format!("http://{}", listener.local_addr()?);
        let seen = Arc::new(Mutex::new(Vec::new()));
        let noted = Arc::clone(&seen);
        runtime.spawn(async move {
            while let Ok((stream, _)) = listener.accept().await {
                let noted = Arc::clone(&noted);
                tokio::spawn(async move {
                    // Une connexion tombée est une épreuve qui a fini.
                    let _ = serve(stream, script, noted).await;
                });
            }
        });
        Ok(Self { base, seen })
    }

    /// Les requêtes reçues jusqu'ici.
    pub(crate) fn seen(&self) -> Vec<Seen> {
        self.seen
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .clone()
    }
}

async fn serve(
    mut stream: TcpStream,
    script: fn(&Seen) -> Answer,
    noted: Arc<Mutex<Vec<Seen>>>,
) -> std::io::Result<()> {
    let seen = read(&mut stream).await?;
    let (status, mime, body) = script(&seen);
    noted
        .lock()
        .unwrap_or_else(PoisonError::into_inner)
        .push(seen);
    let head = format!(
        "HTTP/1.1 {status} X\r\ncontent-type: {mime}\r\ncontent-length: {}\r\nconnection: close\r\n\r\n",
        body.len()
    );
    stream.write_all(head.as_bytes()).await?;
    stream.write_all(&body).await?;
    stream.shutdown().await
}

/// La requête entière : son en-tête, puis `content-length` octets.
async fn read(stream: &mut TcpStream) -> std::io::Result<Seen> {
    let mut bytes = Vec::new();
    let mut chunk = [0_u8; 4096];
    let end = loop {
        let read = stream.read(&mut chunk).await?;
        if read == 0 {
            return Err(std::io::ErrorKind::UnexpectedEof.into());
        }
        bytes.extend_from_slice(&chunk[..read]);
        if let Some(at) = bytes.windows(4).position(|window| window == b"\r\n\r\n") {
            break at;
        }
    };
    let head = String::from_utf8_lossy(&bytes[..end]).into_owned();
    let mut lines = head.lines();
    let first: Vec<&str> = lines.next().unwrap_or_default().split(' ').collect();
    let headers: BTreeMap<String, String> = lines
        .filter_map(|line| line.split_once(':'))
        .map(|(name, value)| (name.trim().to_lowercase(), value.trim().to_owned()))
        .collect();
    let length: usize = headers
        .get("content-length")
        .and_then(|length| length.parse().ok())
        .unwrap_or(0);
    let mut body = bytes[end + 4..].to_vec();
    while body.len() < length {
        let read = stream.read(&mut chunk).await?;
        if read == 0 {
            break;
        }
        body.extend_from_slice(&chunk[..read]);
    }
    Ok(Seen {
        method: first.first().copied().unwrap_or_default().to_owned(),
        path: first.get(1).copied().unwrap_or_default().to_owned(),
        headers,
        body,
    })
}
