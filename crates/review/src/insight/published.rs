//! La liste des posts publiés depuis Svarog (SV-439), écrite dans le
//! dossier de l'analyse à chaque analyse refaite, à côté du fichier de
//! prévision : le serveur MCP la relit au contrôle avant publication
//! (`crates/mcp/src/tools/timeline/checks/published.rs`) pour juger
//! l'originalité d'un montage.
//!
//! **Ni comptes ni textes** n'y sont : pour chaque post relié à son
//! projet, le réseau et le jour en clair, le `.svarog` d'où il vient et
//! l'identité du fichier publié (`link.rs`). Un post que Diffusion n'a
//! pas encore relevé n'a ni réseau ni jour connus : il est nommé
//! « Buffer », son jour « pas encore relevé ». Le format est le contrat des deux
//! côtés, comme celui de la prévision.

use std::path::Path;

use serde::Serialize;

use super::link::Link;

/// Le nom du fichier, dans le dossier de l'analyse du cache.
pub(crate) const FILE: &str = "publies.json";

/// Le contenu du fichier.
#[derive(Serialize)]
struct List<'a> {
    posts: Vec<Post<'a>>,
}

/// Un post publié.
#[derive(Serialize)]
struct Post<'a> {
    network: String,
    day: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    project: Option<&'a Path>,
    #[serde(skip_serializing_if = "Option::is_none")]
    print: Option<&'a str>,
}

/// Le texte du fichier des posts `links`, chacun nommé par `seen` : le
/// réseau et le jour du post de cette clé, s'il a été relevé.
pub(crate) fn text(links: &[Link], seen: impl Fn(&str) -> Option<(String, String)>) -> String {
    let posts = links
        .iter()
        .map(|link| {
            let (network, day) = seen(&link.post)
                .unwrap_or_else(|| ("Buffer".to_owned(), "jour pas encore relevé".to_owned()));
            Post {
                network,
                day,
                project: link.video.as_ref().map(|video| video.project.as_path()),
                print: link.print.as_deref(),
            }
        })
        .collect();
    serde_json::to_string(&List { posts }).unwrap_or_default()
}
