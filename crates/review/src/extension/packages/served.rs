//! Le serveur HTTP local des épreuves du catalogue (SV-529) : il sert
//! l'index et les archives sur `127.0.0.1`, pour que jamais une épreuve ne
//! touche le réseau. Compilé pour les épreuves de ce crate, et sous la
//! feature `fixtures` pour celles des binaires.
//!
//! **HTTP/1.1 réduit au nécessaire** : une requête `GET` par connexion,
//! un corps de longueur connue, puis la connexion fermée. Le serveur
//! retient chaque chemin demandé, pour qu'une épreuve sache ce qui a été
//! lu, et quand.

use std::collections::BTreeMap;
use std::io::{self, BufRead, BufReader, Write};
use std::net::{TcpListener, TcpStream};
use std::sync::{Arc, Mutex, PoisonError};
use std::thread;

use super::pack::Packed;

type Files = Arc<Mutex<BTreeMap<String, Vec<u8>>>>;

/// Un serveur local, qui vit jusqu'à la fin du processus d'épreuve.
#[derive(Clone, Debug)]
pub struct Served {
    base: String,
    files: Files,
    hits: Arc<Mutex<Vec<String>>>,
}

impl Served {
    /// Un serveur sur un port libre du poste, qui ne sert rien encore.
    ///
    /// # Errors
    ///
    /// L'erreur du système si aucun port ne s'ouvre.
    pub fn new() -> io::Result<Self> {
        let listener = TcpListener::bind("127.0.0.1:0")?;
        let served = Self {
            base: format!("http://{}", listener.local_addr()?),
            files: Arc::default(),
            hits: Arc::default(),
        };
        let (files, hits) = (served.files.clone(), served.hits.clone());
        thread::spawn(move || {
            for stream in listener.incoming().flatten() {
                // Un client parti en cours de route ne regarde plus la
                // réponse ; le serveur passe au suivant.
                let _ = answer(stream, &files, &hits);
            }
        });
        Ok(served)
    }

    /// L'adresse de `path`, qui commence par `/`.
    #[must_use]
    pub fn url(&self, path: &str) -> String {
        format!("{}{path}", self.base)
    }

    /// `bytes` servis à `path`.
    pub fn put(&self, path: &str, bytes: Vec<u8>) {
        lock(&self.files).insert(path.to_owned(), bytes);
    }

    /// Les chemins demandés jusqu'ici, dans l'ordre.
    #[must_use]
    pub fn hits(&self) -> Vec<String> {
        self.hits
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .clone()
    }

    /// Ce que `pack` a écrit, servi comme le serait le catalogue publié :
    /// chaque archive à `/<nom de fichier>`, l'index à `/index.json`, ses
    /// adresses réécrites vers ce serveur. Rend l'adresse de l'index.
    ///
    /// # Errors
    ///
    /// L'erreur du système si une archive ne se relit pas.
    pub fn publish(&self, packed: &Packed) -> io::Result<String> {
        let mut index = packed.index.clone();
        for (package, archive) in index.packages.iter_mut().zip(&packed.archives) {
            let name = archive
                .file_name()
                .map(|name| name.to_string_lossy().into_owned())
                .unwrap_or_default();
            self.put(&format!("/{name}"), std::fs::read(archive)?);
            package.url = self.url(&format!("/{name}"));
        }
        let json = serde_json::to_vec(&index).map_err(io::Error::other)?;
        self.put("/index.json", json);
        Ok(self.url("/index.json"))
    }
}

fn lock(files: &Files) -> std::sync::MutexGuard<'_, BTreeMap<String, Vec<u8>>> {
    files.lock().unwrap_or_else(PoisonError::into_inner)
}

/// Une requête lue et sa réponse écrite.
fn answer(stream: TcpStream, files: &Files, hits: &Mutex<Vec<String>>) -> io::Result<()> {
    let mut reader = BufReader::new(stream.try_clone()?);
    let mut first = String::new();
    reader.read_line(&mut first)?;
    let path = first.split_whitespace().nth(1).unwrap_or("/").to_owned();
    let mut line = String::new();
    while reader.read_line(&mut line)? > 2 {
        line.clear();
    }
    hits.lock()
        .unwrap_or_else(PoisonError::into_inner)
        .push(path.clone());
    let body = lock(files).get(&path).cloned();
    let (status, body) = body.map_or(("404 Not Found", Vec::new()), |body| ("200 OK", body));
    let mut stream = stream;
    write!(
        stream,
        "HTTP/1.1 {status}\r\nContent-Length: {}\r\nConnection: close\r\n\r\n",
        body.len()
    )?;
    stream.write_all(&body)?;
    stream.flush()
}
