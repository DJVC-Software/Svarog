//! Ce que le serveur a écrit, lu par une seconde session et rendu en
//! chaînes, chaque temps tel que le serveur l'écrit : les épreuves des
//! poignées le comparent à des littéraux écrits à la main, jamais à ce
//! que la fenêtre garde.

use std::error::Error as StdError;

use serde_json::Value;

use super::Site;
use super::oracle::{entries, names, pages, string};

/// Une timeline telle qu'une seconde session la lit.
#[derive(Debug, PartialEq, Eq)]
pub struct Written {
    /// Chaque clip, dans l'ordre de la suite : le nom de sa piste, le
    /// fichier de son média, sa position, sa fin.
    pub clips: Vec<[String; 4]>,
    /// Chaque fondu, dans l'ordre de la suite : le nom de sa piste, sa
    /// coupe, sa durée.
    pub fades: Vec<[String; 3]>,
}

/// Le projet de `site`, relu par une session qui l'ouvre, le lit page
/// après page, puis le ferme.
pub fn read(site: &Site) -> Result<Written, Box<dyn StdError>> {
    let (timeline, media) = pages(site)?;
    of_pages(&timeline, &media)
}

/// Ce que portent les pages de la timeline, les médias nommés par celles
/// du catalogue : celles de [`read`], ou celles qu'une session de l'agent
/// lit sur le serveur partagé (`shared.rs`).
pub fn of_pages(timeline: &[Value], media: &[Value]) -> Result<Written, Box<dyn StdError>> {
    let media = names(media);
    let tracks = tracks(timeline)?;
    let track = |value: &Value| {
        let id = string(value)?;
        let named = tracks.iter().find(|(known, _)| *known == id);
        named
            .map(|(_, name)| *name)
            .ok_or(format!("piste {id} hors résumé"))
    };
    let mut written = Written {
        clips: Vec::new(),
        fades: Vec::new(),
    };
    for page in timeline {
        for clip in entries(page, "clips") {
            let medium = string(&clip["media_id"])?;
            let file = media.get(medium).copied().unwrap_or(medium);
            let (at, end) = (string(&clip["position"])?, string(&clip["end"])?);
            written
                .clips
                .push([track(&clip["track_id"])?, file, at, end].map(str::to_owned));
        }
        for fade in entries(page, "transitions") {
            let (at, duration) = (string(&fade["at"])?, string(&fade["duration"])?);
            written
                .fades
                .push([track(&fade["track_id"])?, at, duration].map(str::to_owned));
        }
    }
    Ok(written)
}

/// L'identifiant et le nom de chaque piste du résumé, dans son ordre.
fn tracks(timeline: &[Value]) -> Result<Vec<(&str, &str)>, String> {
    let summary = timeline.first().map(|page| entries(page, "tracks"));
    summary
        .unwrap_or_default()
        .into_iter()
        .map(|track| Ok((string(&track["track_id"])?, string(&track["name"])?)))
        .collect()
}

/// Des rangées de littéraux, en chaînes.
pub fn rows<const N: usize>(rows: &[[&str; N]]) -> Vec<[String; N]> {
    rows.iter().map(|row| row.map(str::to_owned)).collect()
}
