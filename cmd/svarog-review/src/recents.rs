//! Les projets récents de l'accueil (SV-355, SV-415) : une liste JSON, dans
//! un fichier du répertoire de données de l'OS (`svarog_platform::paths`),
//! lue au lancement et réécrite à chaque projet que l'accueil fait lancer
//! ou retire. Le fichier est lu et écrit ici, à la frontière ; l'accueil ne
//! reçoit que la liste, jugée.
//!
//! **Chaque récent garde son chemin et sa dernière ouverture**, en
//! secondes depuis l'époque Unix : `{"path": …, "opened": …}`. La liste
//! d'avant SV-415, de chemins seuls, se relit : ses récents n'ont pas de
//! date jusqu'à leur prochaine ouverture.
//!
//! **Ce qui se relit est jugé comme ce qu'on dépose** (`Choice::project`
//! de svarog-review) : un chemin absolu, en UTF-8, d'un fichier `.svarog`.
//! Le reste s'oublie. Un fichier des récents absent, qui ne se lit pas, ou
//! qui n'est pas une liste, ne liste rien : la fenêtre s'ouvre quand même,
//! et le prochain projet lancé le réécrit.
//!
//! **Un récent dont le fichier n'est pas là se montre, grisé, et se
//! garde.** Un disque débranché ou un partage hors ligne au lancement ne
//! dit pas que le projet n'est plus : il ne sort de la liste que poussé par
//! des projets plus récents, ou retiré d'un clic sur l'accueil.

use std::fs;
use std::io;
use std::path::{Path, PathBuf};
use std::time::{SystemTime, UNIX_EPOCH};

use serde_json::{Value, json};
use svarog_review::{Choice, ProjectPath, Recent, Start};

use crate::server::Unwritable;

/// Le nom du fichier, dans le répertoire de données.
pub const FILE: &str = "recents.json";

/// Combien de projets la liste garde.
const KEPT: usize = 30;

/// Un récent tel que le fichier le garde.
struct Entry {
    path: ProjectPath,
    opened: Option<u64>,
}

/// Les récents, du plus récent au plus ancien, et le fichier qui les
/// garde.
pub struct Recents {
    file: PathBuf,
    entries: Vec<Entry>,
}

impl Recents {
    /// Les récents que `file` porte, jugés.
    pub fn read(file: PathBuf) -> Self {
        let written: Vec<Value> = fs::read(&file)
            .ok()
            .and_then(|bytes| serde_json::from_slice(&bytes).ok())
            .unwrap_or_default();
        let entries = written.iter().filter_map(entry).collect();
        Self { file, entries }
    }

    /// Les récents à montrer, du plus récent au plus ancien, chacun dit
    /// manquant si son fichier n'est pas là.
    pub fn listed(&self) -> Vec<Recent> {
        self.entries
            .iter()
            .map(|entry| Recent {
                path: entry.path.clone(),
                opened: entry.opened,
                missing: !Path::new(entry.path.as_str()).is_file(),
            })
            .collect()
    }

    /// Ce que l'accueil reçoit : les récents listés, les dossiers Vidéos et
    /// personnel de l'utilisateur, tels que l'OS les nomme, et le dossier
    /// des affiches `posters`.
    pub fn start(&self, posters: PathBuf) -> Start {
        let user = directories::UserDirs::new();
        Start {
            recents: self.listed(),
            videos: user
                .as_ref()
                .and_then(|user| user.video_dir().map(Path::to_path_buf)),
            home: user.as_ref().map(|user| user.home_dir().to_path_buf()),
            posters: Some(posters),
        }
    }

    /// `path` en tête des récents, une seule fois, ouvert maintenant, puis
    /// le fichier réécrit.
    ///
    /// # Errors
    ///
    /// [`Unwritable`] si le répertoire ou le fichier ne s'écrit pas.
    pub fn record(&mut self, path: &ProjectPath) -> Result<(), Unwritable> {
        let now = SystemTime::now().duration_since(UNIX_EPOCH).ok();
        self.entries.retain(|kept| kept.path != *path);
        let entry = Entry {
            path: path.clone(),
            opened: now.map(|since| since.as_secs()),
        };
        self.entries.insert(0, entry);
        self.entries.truncate(KEPT);
        self.write()
    }

    /// `path` retiré des récents, puis le fichier réécrit.
    ///
    /// # Errors
    ///
    /// [`Unwritable`] si le répertoire ou le fichier ne s'écrit pas.
    pub fn forget(&mut self, path: &ProjectPath) -> Result<(), Unwritable> {
        self.entries.retain(|kept| kept.path != *path);
        self.write()
    }

    /// Le fichier réécrit, son répertoire créé s'il manque.
    fn write(&self) -> Result<(), Unwritable> {
        let unwritable = |source| Unwritable {
            path: self.file.clone(),
            source,
        };
        if let Some(dir) = self.file.parent() {
            fs::create_dir_all(dir).map_err(unwritable)?;
        }
        let written: Vec<Value> = self
            .entries
            .iter()
            .map(|entry| json!({ "path": entry.path.as_str(), "opened": entry.opened }))
            .collect();
        let json = serde_json::to_vec_pretty(&written).map_err(io::Error::from);
        fs::write(&self.file, json.map_err(unwritable)?).map_err(unwritable)
    }
}

/// Le récent que `written` décrit : un chemin seul, comme avant SV-415, ou
/// un chemin et sa dernière ouverture ; `None` pour ce que l'accueil ne
/// prendrait pas.
fn entry(written: &Value) -> Option<Entry> {
    let (path, opened) = match written {
        Value::String(path) => (path.as_str(), None),
        Value::Object(fields) => (
            fields.get("path")?.as_str()?,
            fields.get("opened").and_then(Value::as_u64),
        ),
        _ => return None,
    };
    let Ok(Choice::Open(path)) = Choice::project(Path::new(path)) else {
        return None;
    };
    Some(Entry { path, opened })
}

#[cfg(test)]
mod tests;
