//! Le client d'épreuve du binaire : il le lance, lui parle JSON-RPC ligne
//! à ligne sur stdin, et lit stdout.
//!
//! Partagé par cinq bancs — `initialize.rs`, qui mesure ce que le
//! serveur annonce, `roots.rs`, qui mesure ce que `--root` borne,
//! `text_layer/main.rs`, qui rend un titre posé par l'outil,
//! `preview/main.rs`, qui regarde une trame, et `montage/main.rs`, qui
//! compte ce que coûte un épisode. Cargo compile ce module dans chacun
//! des cinq binaires de test, et **chaque item est utilisé par les
//! cinq** : rien n'est laissé au cas où, sans quoi un `dead_code`
//! tomberait d'un côté.

use std::error::Error as StdError;
use std::fs;
use std::io::{self, BufRead, BufReader, Write};
use std::path::{Path, PathBuf};
use std::process::{self, Child, Command, ExitStatus, Stdio};
use std::sync::mpsc::{self, Receiver};
use std::thread;
use std::time::{Duration, Instant};

use serde_json::{Value, json};

pub type TestResult = Result<(), Box<dyn StdError>>;

/// Au-delà, le serveur ne répond pas : le test échoue au lieu de pendre.
///
/// Une minute, et non dix secondes : le premier `render_start` ou le
/// premier `preview` d'un serveur bâtit le moteur, et la sonde des
/// encodeurs matériels y coûte jusqu'à cinq secondes par candidat. Mesuré
/// sur ce poste chargé le 2026-10-08 (SV-149) : 9,7 s de sonde, puis une
/// trame et son image, pour un appel qui dépassait les dix secondes et
/// faisait tomber l'épreuve sur un serveur qui répondait.
const RESPONSE_TIMEOUT: Duration = Duration::from_mins(1);

/// Au-delà, le serveur ne sort pas quand stdin se ferme : il est tué.
const EXIT_TIMEOUT: Duration = Duration::from_secs(10);

/// Le binaire lancé ; ses lignes de stdout arrivent par un fil, pour lire
/// avec délai.
pub struct Server {
    child: Child,
    lines: Receiver<io::Result<String>>,
    /// Son répertoire de cache, à lui seul ([`own_cache`]).
    cache: PathBuf,
}

impl Server {
    /// Le binaire lancé avec `args` : la seule porte vers son analyseur de
    /// ligne de commande depuis une session réelle. `vars` s'ajoutent à
    /// son environnement : un répertoire de données à l'épreuve, que la
    /// bibliothèque de bruitages remplit (SV-476).
    pub fn spawn_with(args: &[&str], vars: &[(&str, &Path)]) -> Result<Self, Box<dyn StdError>> {
        let cache = own_cache()?;
        let mut child = Command::new(env!("CARGO_BIN_EXE_svarog-mcp"))
            .args(args)
            .envs(vars.iter().copied())
            // Le câblage du service des médias crée son cache au démarrage
            // (SV-141) : sous la cible, pas dans le répertoire de cache du
            // poste, qu'un test n'a pas à remplir.
            .env("SVAROG_CACHE_DIR", &cache)
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .stderr(Stdio::inherit())
            .spawn()?;
        let stdout = child.stdout.take().ok_or("stdout du serveur absent")?;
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
            lines,
            cache,
        })
    }

    pub fn send(&mut self, message: &Value) -> Result<(), Box<dyn StdError>> {
        let stdin = self.child.stdin.as_mut().ok_or("stdin du serveur absent")?;
        serde_json::to_writer(&mut *stdin, message)?;
        stdin.write_all(b"\n")?;
        stdin.flush()?;
        Ok(())
    }

    /// La prochaine ligne de stdout, qui doit être du JSON : rien d'autre
    /// n'y passe.
    pub fn next_message(&self) -> Result<Value, Box<dyn StdError>> {
        let line = self.lines.recv_timeout(RESPONSE_TIMEOUT)??;
        Ok(serde_json::from_str(&line)?)
    }

    /// Ferme stdin, ce qu'un client fait pour arrêter le serveur, et attend
    /// sa sortie ; tué s'il ne sort pas dans le délai, et attendu encore :
    /// sous Windows, l'exécutable reste verrouillé tant que le processus
    /// n'a pas fini de mourir.
    pub fn close(&mut self) -> Result<ExitStatus, Box<dyn StdError>> {
        drop(self.child.stdin.take());
        let deadline = Instant::now() + EXIT_TIMEOUT;
        loop {
            if let Some(status) = self.child.try_wait()? {
                return Ok(status);
            }
            if Instant::now() > deadline {
                self.child.kill()?;
                self.child.wait()?;
                return Err("le serveur ne sort pas quand stdin se ferme".into());
            }
            thread::sleep(Duration::from_millis(10));
        }
    }

    /// Ce que stdout a encore porté ; à appeler après `close`, quand la fin
    /// de stdout a rendu la main au fil de lecture.
    pub fn drain(&self) -> Result<Vec<String>, Box<dyn StdError>> {
        Ok(self.lines.iter().collect::<io::Result<Vec<_>>>()?)
    }
}

impl Drop for Server {
    fn drop(&mut self) {
        // Un test qui tombe avant `close` ne doit pas laisser vivre son
        // serveur : un serveur qui ne sort pas à la fin de stdin — bloqué,
        // ou servant un autre transport — verrouillerait sous Windows
        // l'exécutable que la construction suivante doit remplacer. Fermé
        // déjà, `close` relit la sortie connue. Son échec n'a plus personne
        // à qui se dire : le serveur est mort, tué au besoin.
        let _ = self.close();
        // Un serveur qui n'est pas sorti tient encore son index ouvert, et
        // Windows refuse alors l'effacement : le répertoire reste, sous la
        // cible, et ne gêne aucun autre serveur, qui a le sien.
        let _ = fs::remove_dir_all(&self.cache);
    }
}

/// Un répertoire de cache neuf, à un seul serveur.
///
/// Le câblage réécrit l'index du cache à chaque démarrage, par un
/// provisoire au nom fixe puis un renommage (`crates/media/src/cache/disk.rs`) :
/// deux serveurs qui démarrent ensemble sur un même répertoire se volent
/// ce provisoire, et le perdant s'arrête sur « os error 2 » ou « os error
/// 5 ». nextest joue les tests des trois bancs dans des processus
/// concurrents ; `create_dir` n'accorde un nom qu'à un seul appelant, quel
/// que soit son processus.
fn own_cache() -> Result<PathBuf, Box<dyn StdError>> {
    let parent = Path::new(env!("CARGO_TARGET_TMPDIR")).join("mcp-cache");
    fs::create_dir_all(&parent)?;
    for attempt in 0..u32::MAX {
        let dir = parent.join(format!("{}-{attempt}", process::id()));
        match fs::create_dir(&dir) {
            Ok(()) => return Ok(dir),
            // Le reste d'une exécution passée sous le même numéro de
            // processus, ou un autre serveur de ce test : le nom suivant.
            Err(error) if error.kind() == io::ErrorKind::AlreadyExists => {}
            Err(error) => return Err(error.into()),
        }
    }
    Err(format!("aucun répertoire de cache libre sous {}", parent.display()).into())
}

pub fn initialize_request(id: u64, protocol_version: &str) -> Value {
    json!({
        "jsonrpc": "2.0",
        "id": id,
        "method": "initialize",
        "params": {
            "protocolVersion": protocol_version,
            "capabilities": {},
            "clientInfo": { "name": "svarog-mcp-test", "version": "0" }
        }
    })
}
