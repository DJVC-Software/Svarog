//! Le répertoire de travail d'un test : neuf, vide, à lui seul, et effacé
//! quand il finit — avec le cache de son serveur, rangé à côté.
//!
//! **Neuf, pas seulement nommé à soi.** Le nom portait le processus et un
//! compteur, et le répertoire se créait par `create_dir_all`, qui rend un
//! répertoire déjà là sans rien dire. Or un répertoire résiste parfois à
//! son effacement — un verrou de projet encore ouvert sous Windows —, et
//! Windows réattribue vite un numéro de processus : un test pouvait ainsi
//! hériter du répertoire d'une passe morte, `voix/` compris, et reprendre
//! une phrase qu'il croyait payer. Les épreuves de reprise de SV-148 sont
//! les premières dont l'issue dépend de ce que le répertoire contient. Le
//! nom porte donc aussi l'instant, et le répertoire naît par `create_dir`,
//! qui refuse un répertoire déjà là : un nom pris est sauté.

use std::fs;
use std::io;
use std::path::{Path, PathBuf};
use std::process;
use std::sync::atomic::{AtomicU64, Ordering};
use std::time::{SystemTime, UNIX_EPOCH};

mod tests;

/// Combien de noms essayer avant de renoncer : un nom pris est un reste
/// d'une passe morte, et un second nom pris d'affilée est déjà une anomalie.
const ATTEMPTS: usize = 16;

/// Un répertoire de travail à soi, effacé quand le test finit.
pub(crate) struct Workspace(PathBuf);

impl Workspace {
    /// Un répertoire neuf que nul autre ne partage : le processus, l'instant
    /// et un compteur, pour que deux tests du même binaire ne se disputent
    /// pas un cache, sous `cargo test` comme sous `nextest`.
    ///
    /// # Errors
    ///
    /// Celle du système si le répertoire ne se crée pas.
    pub(crate) fn new() -> io::Result<Self> {
        static NEXT: AtomicU64 = AtomicU64::new(0);
        let temp = std::env::temp_dir();
        let candidates = std::iter::repeat_with(|| {
            let instant = SystemTime::now()
                .duration_since(UNIX_EPOCH)
                .map_or(0, |since| since.as_nanos());
            let rank = NEXT.fetch_add(1, Ordering::Relaxed);
            temp.join(format!("svarog-mcp-{}-{instant}-{rank}", process::id()))
        });
        fresh(candidates.take(ATTEMPTS)).map(Self)
    }

    /// Le répertoire lui-même : la seule racine que le serveur d'épreuve
    /// déclare, avec celle des fixtures.
    pub(crate) fn path(&self) -> &Path {
        &self.0
    }

    /// Un chemin hors de toute racine déclarée, dans le répertoire
    /// temporaire du système : ce qu'un test d'évasion vise.
    pub(crate) fn outside(&self, name: &str) -> PathBuf {
        let mut beside = self.0.clone().into_os_string();
        beside.push("-dehors-");
        beside.push(name);
        PathBuf::from(beside)
    }
}

impl Drop for Workspace {
    fn drop(&mut self) {
        // Un répertoire temporaire qui résiste n'a pas à faire échouer un
        // test qui, lui, a conclu ; le suivant ne le reprendra pas.
        let _ = fs::remove_dir_all(&self.0);
        let _ = fs::remove_dir_all(cache_beside(&self.0));
    }
}

/// Le premier des `candidates` qui naît vide sous nos yeux, et dont le
/// cache voisin n'existe pas encore.
///
/// # Errors
///
/// Celle du système pour une autre cause qu'un nom pris ; `AlreadyExists`
/// si tous les noms l'étaient.
fn fresh(candidates: impl IntoIterator<Item = PathBuf>) -> io::Result<PathBuf> {
    for dir in candidates {
        if cache_beside(&dir).exists() {
            continue;
        }
        match fs::create_dir(&dir) {
            Ok(()) => return Ok(dir),
            Err(error) if error.kind() == io::ErrorKind::AlreadyExists => {}
            Err(error) => return Err(error),
        }
    }
    Err(io::Error::from(io::ErrorKind::AlreadyExists))
}

/// Le cache d'un serveur d'épreuve : à côté du répertoire de travail, donc
/// **hors** de toute racine déclarée.
///
/// Dérivé en un seul endroit : le harnais le crée, et [`Workspace`] l'efface
/// par la même fonction.
pub(crate) fn cache_beside(root: &Path) -> PathBuf {
    let mut beside = root.as_os_str().to_os_string();
    beside.push(".cache");
    PathBuf::from(beside)
}

/// Où le faux moteur de synthèse rend ses fichiers : sous le cache, hors
/// des racines, comme les adaptateurs réels (`<cache>/synth`) — et effacé
/// avec lui par [`Workspace`].
pub(crate) fn synth_dir(root: &Path) -> PathBuf {
    cache_beside(root).join("synth")
}
