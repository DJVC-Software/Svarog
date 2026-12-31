//! La catégorie « Bruitages » (SV-476) : le dossier de la bibliothèque de
//! bruitages que `add_sfx` lit, rangé par nom, montré par nom.
//!
//! **Rempli à la première vue**, sur un fil à part : la génération prend
//! quelques dizaines de millisecondes, que l'image n'a pas à attendre. La
//! liste se relit quand elle est finie.
//!
//! **Une ligne par variante, sous son nom.** Une variante générée se
//! montre « whoosh 2 », le nom et son rang ; un son déposé, par son nom de
//! fichier.

use std::path::{Path, PathBuf};
use std::sync::mpsc::{self, Receiver};
use std::thread;

use egui::Context;
use svarog_media::sfx;

/// Un fichier de la catégorie : son chemin, le nom de bruitage sous
/// lequel il se range, et ce que sa ligne montre.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(super) struct Listed {
    pub(super) path: PathBuf,
    pub(super) group: String,
    pub(super) title: String,
}

/// La génération du dossier : à lancer, en cours, ou faite.
#[derive(Debug, Default)]
pub(super) struct Filling {
    started: bool,
    running: Option<Receiver<Result<(), String>>>,
}

impl Filling {
    /// La génération lancée sur `dir` si elle ne l'a jamais été ; son
    /// issue quand elle vient de finir, ce qu'elle a refusé en erreur.
    pub(super) fn poll(&mut self, dir: &Path, ctx: &Context) -> Option<Result<(), String>> {
        if !self.started {
            self.started = true;
            let (sender, receiver) = mpsc::channel();
            let (dir, ctx) = (dir.to_path_buf(), ctx.clone());
            thread::spawn(move || {
                let refused = sfx::fill(&dir).map_err(|error| error.to_string());
                // La fenêtre fermée entre-temps ne lit plus : rien à dire.
                let _closed = sender.send(refused);
                ctx.request_repaint();
            });
            self.running = Some(receiver);
        }
        let done = self.running.as_ref()?.try_recv().ok()?;
        self.running = None;
        Some(done)
    }
}

/// Les fichiers de `dir`, nom par nom, dans l'ordre des variantes ; aucun
/// pour un dossier illisible ou absent.
pub(super) fn listed(dir: &Path) -> Vec<Listed> {
    let Ok(sounds) = sfx::catalog(dir) else {
        return Vec::new();
    };
    sounds
        .into_iter()
        .flat_map(|sound| {
            let group = sound.name;
            sound.variants.into_iter().map(move |path: PathBuf| Listed {
                title: title(&group, &path),
                group: group.clone(),
                path,
            })
        })
        .collect()
}

/// La ligne de `path`, variante de `group` : « whoosh 2 » pour la
/// générée `whoosh-2.wav`, le nom de fichier sans extension sinon.
fn title(group: &str, path: &Path) -> String {
    let stem = path
        .file_stem()
        .map(|stem| stem.to_string_lossy().into_owned())
        .unwrap_or_default();
    match stem
        .strip_prefix(group)
        .and_then(|rest| rest.strip_prefix('-'))
    {
        Some(rank) if rank.parse::<u32>().is_ok() => format!("{group} {rank}"),
        _ => stem,
    }
}

#[cfg(test)]
mod tests {
    use std::path::Path;

    use super::title;

    #[test]
    fn a_generated_variant_shows_its_name_and_rank_and_a_dropped_one_its_file() {
        assert_eq!(
            title("whoosh", Path::new("/b/whoosh/whoosh-2.wav")),
            "whoosh 2"
        );
        assert_eq!(
            title("whoosh", Path::new("/b/whoosh/Vent du nord.flac")),
            "Vent du nord"
        );
    }
}
