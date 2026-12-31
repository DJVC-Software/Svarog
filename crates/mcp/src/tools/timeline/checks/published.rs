//! Les posts publiés depuis Svarog, tels que Diffusion les écrit dans le
//! dossier de l'analyse du cache, à côté du fichier de prévision
//! (`crates/review/src/insight/published.rs`) : le conseil `originality`
//! les compare au projet ouvert et à ses médias.
//!
//! **La fenêtre et le serveur ne partagent que la forme JSON** : chaque
//! post dit son réseau et son jour en clair, le `.svarog` d'où il vient
//! s'il a été trouvé, et l'identité de son fichier — taille, BLAKE3 du
//! premier et du dernier mébioctet, `taille:début:fin` — la même que
//! l'empreinte des médias importés ([`print`]). Sans fichier, Diffusion
//! n'a rien dit : le conseil répond « non vérifié ».

use std::fs;
use std::path::{Path, PathBuf};

use serde::Deserialize;
use svarog_media::MediaFingerprint;
use svarog_timeline::Published;

/// Le nom du fichier, dans le dossier de l'analyse.
pub(super) const FILE: &str = "publies.json";
/// Le plus gros fichier relu : quelques centaines de posts.
const MAX_READ: u64 = 4 << 20;

/// Le fichier.
#[derive(Deserialize)]
struct List {
    posts: Vec<Post>,
}

/// Un post.
#[derive(Deserialize)]
struct Post {
    network: String,
    day: String,
    #[serde(default)]
    project: Option<PathBuf>,
    #[serde(default)]
    print: Option<String>,
}

/// L'identité du contenu d'un média, sous la forme du fichier.
pub(super) fn print(fingerprint: &MediaFingerprint) -> String {
    format!(
        "{}:{}:{}",
        fingerprint.size, fingerprint.head, fingerprint.tail
    )
}

/// Les posts du fichier `file` des posts publiés, chacun rapproché du
/// projet `project` ; `None` sans fichier lisible.
pub(super) fn published(file: Option<&Path>, project: &Path) -> Option<Vec<Published>> {
    let file = file?;
    let small = fs::metadata(file).is_ok_and(|meta| meta.is_file() && meta.len() <= MAX_READ);
    if !small {
        return None;
    }
    let list: List = serde_json::from_str(&fs::read_to_string(file).ok()?).ok()?;
    let same = |other: &Path| other == project || same_file(other, project);
    Some(
        list.posts
            .into_iter()
            .map(|post| Published {
                network: post.network,
                day: post.day,
                same_project: post.project.as_deref().is_some_and(same),
                print: post.print,
            })
            .collect(),
    )
}

/// Vrai si `one` et `other` désignent le même fichier, liens résolus.
fn same_file(one: &Path, other: &Path) -> bool {
    match (one.canonicalize(), other.canonicalize()) {
        (Ok(one), Ok(other)) => one == other,
        _ => false,
    }
}
