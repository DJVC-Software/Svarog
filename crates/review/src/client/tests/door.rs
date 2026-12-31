//! Une porte HTTP brute, sur un `TcpListener` de `std` : à chaque requête,
//! elle note la ligne et les en-têtes reçus, rend la réponse que l'épreuve
//! lui a écrite, puis ferme la connexion. Elle joue ce que la porte de
//! `svarog-mcp` rend à un jeton refusé (`cmd/svarog-mcp/src/http/guard.rs`),
//! sans lancer de serveur.

use std::io::{self, BufRead, BufReader, Read, Write};
use std::net::{TcpListener, TcpStream};
use std::sync::{Arc, Mutex, PoisonError};
use std::thread;

/// Le corps que la porte de `svarog-mcp` écrit sous son `401`.
pub const REFUSED: &str = "jeton absent ou refusé";

/// Une requête reçue : sa ligne, et ses en-têtes, noms en minuscules.
#[derive(Debug, Clone)]
pub struct Seen {
    pub line: String,
    pub headers: Vec<(String, String)>,
}

impl Seen {
    /// La valeur de l'en-tête `name`, en minuscules.
    pub fn header(&self, name: &str) -> Option<&str> {
        self.headers
            .iter()
            .find(|(seen, _)| seen == name)
            .map(|(_, value)| value.as_str())
    }
}

/// La porte, vue de l'épreuve.
pub struct Door {
    /// Le point qu'elle sert, `http://127.0.0.1:<port>/mcp`.
    pub url: String,
    seen: Arc<Mutex<Vec<Seen>>>,
}

impl Door {
    /// Une porte qui rend à chaque requête ce qu'`answer` écrit pour son
    /// rang, depuis zéro, sur un port libre.
    pub fn open(answer: impl Fn(usize) -> String + Send + 'static) -> io::Result<Self> {
        let listener = TcpListener::bind("127.0.0.1:0")?;
        let url = format!("http://{}/mcp", listener.local_addr()?);
        let seen = Arc::new(Mutex::new(Vec::new()));
        let noted = Arc::clone(&seen);
        // Le fil attend la connexion suivante jusqu'à la fin du processus
        // de l'épreuve.
        thread::spawn(move || {
            for (rank, stream) in listener.incoming().enumerate() {
                // Une connexion qui ne se lit pas n'a rien à noter : le
                // client voit la connexion fermée, et l'épreuve ce qu'il en
                // fait.
                let _ = stream.and_then(|stream| serve(stream, &answer(rank), &noted));
            }
        });
        Ok(Self { url, seen })
    }

    /// Chaque requête reçue, dans l'ordre.
    pub fn seen(&self) -> Vec<Seen> {
        self.seen
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .clone()
    }
}

/// Note la requête de `stream`, avant d'y répondre : le client qui lit la
/// réponse la trouve notée.
fn serve(mut stream: TcpStream, answer: &str, noted: &Mutex<Vec<Seen>>) -> io::Result<()> {
    let seen = read(&mut BufReader::new(stream.try_clone()?))?;
    noted
        .lock()
        .unwrap_or_else(PoisonError::into_inner)
        .push(seen);
    stream.write_all(answer.as_bytes())?;
    stream.flush()
}

/// La ligne et les en-têtes d'une requête, son corps lu et jeté.
fn read(reader: &mut BufReader<TcpStream>) -> io::Result<Seen> {
    let mut line = String::new();
    reader.read_line(&mut line)?;
    let mut headers = Vec::new();
    loop {
        let mut header = String::new();
        reader.read_line(&mut header)?;
        let Some((name, value)) = header.trim_end().split_once(':') else {
            break;
        };
        headers.push((name.trim().to_ascii_lowercase(), value.trim().to_owned()));
    }
    let seen = Seen {
        line: line.trim_end().to_owned(),
        headers,
    };
    let length = seen.header("content-length").map_or(Ok(0), str::parse);
    let mut body = vec![0; length.map_err(io::Error::other)?];
    reader.read_exact(&mut body)?;
    Ok(seen)
}

/// Le refus de la porte de `svarog-mcp` : `401`, `WWW-Authenticate:
/// Bearer`, et [`REFUSED`].
pub fn refusing(_rank: usize) -> String {
    response("401 Unauthorized", "www-authenticate: Bearer\r\n", REFUSED)
}

/// Une réponse de statut `status`, d'en-têtes `headers` — chacun fini par
/// `\r\n` — et de corps `body`.
pub fn response(status: &str, headers: &str, body: &str) -> String {
    let length = body.len();
    format!(
        "HTTP/1.1 {status}\r\n{headers}content-length: {length}\r\nconnection: close\r\n\r\n{body}"
    )
}
