//! Les traces d'une plateforme dans les métadonnées d'un média (SV-439) :
//! un fichier téléchargé de `TikTok`, `YouTube` ou Instagram, ou sorti de
//! `CapCut`, porte souvent leur logo dans l'image.
//!
//! **Une vérification déclarative, pas une détection du logo** :
//! reconnaître un filigrane dans l'image demanderait un modèle, que
//! Svarog n'a pas. Les métadonnées, elles, se lisent sans décoder : le
//! conteneur les range dans son en-tête (`moov`, `udta`, `hdlr`), au
//! début ou à la fin du fichier. Le premier et le dernier mébioctet,
//! ceux que l'empreinte du média hache déjà, y suffisent. Les traces
//! connues sont peu nombreuses et rien ne garantit qu'un réseau les
//! garde : une trace absente ne prouve rien, et le conseil le dit.

use std::fs::File;
use std::io::{self, Read, Seek, SeekFrom};
use std::path::Path;

use svarog_timeline::{Mark, Network};

use crate::roots::Roots;

/// Octets lus à chaque bout du fichier : un mébioctet.
const WINDOW: u64 = 1 << 20;

/// Une trace : ce qui se cherche, en minuscules, le réseau qu'elle
/// trahit, et ce que le conseil en cite.
type Trace = (&'static str, Option<Network>, &'static str);

/// Les traces connues, la plus précise d'abord : `CapCut` avant les
/// réseaux, son éditeur étant aussi celui de `TikTok`.
const TRACES: [Trace; 7] = [
    ("capcut", None, "CapCut (nom de l'application)"),
    (
        "com.lemon.lv",
        None,
        "CapCut (identifiant de l'application)",
    ),
    (
        "vid:v0",
        Some(Network::TikTok),
        "TikTok (commentaire « vid: » de ses vidéos)",
    ),
    ("tiktok", Some(Network::TikTok), "TikTok (son nom)"),
    (
        "produced by google",
        Some(Network::Shorts),
        "YouTube (gestionnaire « ISO Media file produced by Google »)",
    ),
    ("instagram", Some(Network::Reels), "Instagram (son nom)"),
    ("snapchat", None, "Snapchat (son nom)"),
];

/// La trace lue dans les métadonnées du média en `path`, s'il est sous
/// `roots` et en porte une ; aucune s'il ne se lit pas.
pub(super) fn mark(path: &Path, roots: &Roots) -> Option<Mark> {
    if !roots.admits(path) {
        return None;
    }
    let ends = ends(path).ok()?;
    traced(&ends)
}

/// La première trace connue dans `bytes`, sans égard à la casse.
pub(super) fn traced(bytes: &[u8]) -> Option<Mark> {
    let lowered = bytes.to_ascii_lowercase();
    TRACES.iter().find_map(|(needle, network, said)| {
        let found = lowered
            .windows(needle.len())
            .any(|window| window == needle.as_bytes());
        found.then(|| Mark {
            network: *network,
            trace: format!("{said}, lu dans ses métadonnées"),
        })
    })
}

/// Le premier et le dernier mébioctet du fichier, à la suite.
fn ends(path: &Path) -> io::Result<Vec<u8>> {
    let mut file = File::open(path)?;
    let size = file.metadata()?.len();
    let mut bytes = Vec::new();
    file.by_ref().take(WINDOW).read_to_end(&mut bytes)?;
    if size > WINDOW {
        file.seek(SeekFrom::Start(size.saturating_sub(WINDOW).max(WINDOW)))?;
        file.take(WINDOW).read_to_end(&mut bytes)?;
    }
    Ok(bytes)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_youtube_handler_betrays_a_download_from_youtube() {
        let bytes = b"\0\0hdlrvide\0ISO Media file produced by Google Inc.\0";
        let mark = traced(bytes);
        assert_eq!(mark.map(|mark| mark.network), Some(Some(Network::Shorts)));
    }

    #[test]
    fn capcut_is_told_before_tiktok_whose_editor_it_shares() {
        let mark = traced(b"comment=CapCut tiktok");
        assert_eq!(mark.map(|mark| mark.network), Some(None));
    }

    #[test]
    fn a_file_without_any_known_trace_has_no_mark() {
        assert_eq!(traced(b"ftypisomLavf61.7.100 handler VideoHandler"), None);
    }
}
