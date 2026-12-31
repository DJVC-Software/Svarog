//! Le lien d'un post publié depuis Svarog (SV-372) à son projet
//! (SV-435) : l'identifiant que Buffer a donné au post, le fichier
//! publié, et ce que la vidéo contient, lu dans le `.svarog` trouvé à
//! côté du fichier.
//!
//! **Le projet se trouve à côté de l'export** : la fenêtre ne connaît du
//! montage que le fichier qu'on lui demande de publier. Le `.svarog` le
//! plus récent du dossier de l'export, sinon du dossier au-dessus, est
//! tenu pour son projet. Il se lit en lecture seule, sans serveur : la
//! fenêtre n'ouvre jamais un projet (SV-240), elle en lit le texte.
//!
//! **Et l'identité du fichier publié** (SV-439) : sa taille et le BLAKE3
//! de son premier et de son dernier mébioctet, l'empreinte même des
//! médias importés. Le contrôle avant publication la compare aux médias
//! d'un montage : un fichier déjà publié qui repart tel quel se
//! reconnaît (`published.rs`).

use std::fs;
use std::path::{Path, PathBuf};
use std::time::SystemTime;

use serde::{Deserialize, Serialize};
use svarog_timeline::Timecode;

use super::project::{self, Video};

/// Le plus gros `.svarog` lu : un projet de dix mille clips tient en
/// quelques mégaoctets.
const MAX_PROJECT: u64 = 64 << 20;

/// Un post publié depuis Svarog, relié à son projet.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub(crate) struct Link {
    /// L'identifiant Buffer du post.
    pub post: String,
    /// Le fichier publié.
    pub file: PathBuf,
    /// Ce que la vidéo contient, si son projet a été trouvé et lu.
    #[serde(default)]
    pub video: Option<Video>,
    /// L'identité du fichier publié, `taille:début:fin` ; absente d'un
    /// lien d'avant SV-439, ou d'un fichier qui ne se lisait pas.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub print: Option<String>,
}

impl Link {
    /// Le lien du post `post`, qui publie `file`, avec la fiche de son
    /// projet s'il en a un à côté.
    pub(crate) fn new(post: String, file: &Path) -> Self {
        let video = near(file).and_then(|project| read(&project));
        Self {
            post,
            file: file.to_path_buf(),
            video,
            print: print(file),
        }
    }
}

/// L'identité de `file`, sous la forme que le serveur relit
/// (`crates/mcp/src/tools/timeline/checks/published.rs`).
fn print(file: &Path) -> Option<String> {
    let print = svarog_media::fingerprint(file, Timecode::ZERO).ok()?;
    Some(format!("{}:{}:{}", print.size, print.head, print.tail))
}

/// Le projet de `file` : le `.svarog` le plus récent de son dossier, puis
/// du dossier au-dessus.
fn near(file: &Path) -> Option<PathBuf> {
    let folder = file.parent()?;
    newest(folder).or_else(|| newest(folder.parent()?))
}

/// Le `.svarog` le plus récemment écrit de `folder`.
fn newest(folder: &Path) -> Option<PathBuf> {
    let entries = fs::read_dir(folder).ok()?;
    entries
        .filter_map(Result::ok)
        .map(|entry| entry.path())
        .filter(|path| path.extension().is_some_and(|ext| ext == "svarog"))
        .filter_map(|path| {
            let written = fs::metadata(&path).and_then(|meta| meta.modified()).ok()?;
            Some((written, path))
        })
        .max_by_key(|(written, _): &(SystemTime, PathBuf)| *written)
        .map(|(_, path)| path)
}

/// La fiche de la vidéo du projet `path`, et sa série : le nom de son
/// dossier.
fn read(path: &Path) -> Option<Video> {
    let size = fs::metadata(path).ok()?.len();
    if size > MAX_PROJECT {
        return None;
    }
    let bytes = fs::read(path).ok()?;
    let mut video = project::video(&bytes)?;
    video.project = path.to_path_buf();
    video.series = path
        .parent()
        .and_then(Path::file_name)
        .map(|name| name.to_string_lossy().into_owned())
        .unwrap_or_default();
    Some(video)
}
