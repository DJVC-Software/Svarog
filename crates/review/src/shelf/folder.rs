//! « Ajouter un dossier… » sous Bruitages (SV-489) : un nom tapé, un
//! dossier choisi par le sélecteur du bureau (SV-376), et chacun de ses
//! sons rangé comme une variante de ce nom, comme le fait
//! `media_import {sfx_library}` (`svarog_media::sfx::shelve`).
//!
//! **Hors du fil de la fenêtre** : un ffmpeg par son. Le fil rend ce qu'il
//! a rangé et refusé, que la ligne sous le bouton dit.
//!
//! **Le dossier choisi n'est que lu** : rien n'y est écrit.

use std::path::{Path, PathBuf};
use std::sync::mpsc::{self, Receiver};
use std::thread;
use std::time::Duration;

use egui::Context;
use svarog_media::sfx::{self, ShelfReport, Shelving};

use crate::picker::{Pick, Picker};

/// Le délai du décodage d'un son : celui du serveur.
const TIMEOUT: Duration = Duration::from_secs(60);

/// Le nom tapé, le sélecteur et le rangement en cours.
#[derive(Debug, Default)]
pub(crate) struct Folder {
    /// Le nom sous lequel ranger, tel que tapé.
    pub(crate) name: String,
    picker: Picker<()>,
    /// Le nom du rangement en cours, et sa fin.
    running: Option<(String, Receiver<Result<ShelfReport, String>>)>,
}

impl Folder {
    /// Vrai tant que le sélecteur est ouvert ou qu'un rangement tourne.
    pub(crate) const fn busy(&self) -> bool {
        self.picker.open() || self.running.is_some()
    }

    /// Le sélecteur ouvert si le nom tapé en est un ; ce qui le refuse
    /// sinon.
    pub(crate) fn ask(&mut self, ctx: &Context) -> Option<String> {
        if !sfx::valid_name(self.name.trim()) {
            return Some("Nom : minuscules, chiffres et tirets, comme porte-bois.".to_owned());
        }
        self.picker.ask((), Pick::Sounds, ctx);
        None
    }

    /// Le sélecteur que `program` ouvre, à la place de zenity.
    pub(crate) fn pick_with(&mut self, program: PathBuf) {
        self.picker = Picker::new(program);
    }

    /// Le dossier choisi mis à ranger dans `library`, et ce qu'il y a à
    /// dire : le rangement lancé, ou fini.
    pub(crate) fn poll(&mut self, library: &Path, ctx: &Context) -> Option<String> {
        if let Some(((), chosen)) = self.picker.take() {
            let name = self.name.trim().to_owned();
            let receiver = shelving(chosen, library.to_path_buf(), name.clone(), ctx);
            self.running = Some((name, receiver));
            return Some("Rangement en cours…".to_owned());
        }
        let (name, receiver) = self.running.as_ref()?;
        let done = receiver.try_recv().ok()?;
        let told = said(name, done);
        self.running = None;
        Some(told)
    }
}

/// Les sons de `dir` rangés sous `name` dans `library`, sur un fil qui
/// réveille `ctx` à la fin.
fn shelving(
    dir: PathBuf,
    library: PathBuf,
    name: String,
    ctx: &Context,
) -> Receiver<Result<ShelfReport, String>> {
    let (sender, done) = mpsc::channel();
    let ctx = ctx.clone();
    thread::spawn(move || {
        let request = Shelving {
            ffmpeg: Path::new("ffmpeg"),
            library: &library,
            name: &name,
            timeout: TIMEOUT,
        };
        let report = sfx::sources(&dir)
            .and_then(|files| sfx::shelve(&request, &files))
            .map_err(|error| error.to_string());
        // Une fenêtre fermée pendant le rangement ne lit plus la file.
        let _ = sender.send(report);
        ctx.request_repaint();
    });
    done
}

/// Ce que la ligne dit d'un rangement fini sous `name`.
fn said(name: &str, done: Result<ShelfReport, String>) -> String {
    let report = match done {
        Ok(report) => report,
        Err(why) => return format!("Rien de rangé : {why}"),
    };
    let count = report.shelved.len();
    let told = match count {
        0 => format!("Aucun son rangé sous {name}."),
        1 => format!("1 son rangé sous {name}."),
        _ => format!("{count} sons rangés sous {name}."),
    };
    let refused: Vec<String> = report
        .declined
        .iter()
        .map(|declined| {
            let file = declined.source.file_name().unwrap_or_default();
            format!("{} ({})", file.to_string_lossy(), declined.reason)
        })
        .collect();
    if refused.is_empty() {
        told
    } else {
        format!("{told} Refusés : {}.", refused.join(", "))
    }
}

#[cfg(test)]
mod tests {
    use std::path::PathBuf;

    use svarog_media::sfx::{Declined, ShelfReport};

    use super::said;

    #[test]
    fn the_line_counts_what_is_shelved_and_names_what_is_refused() {
        let report = ShelfReport {
            shelved: Vec::new(),
            declined: vec![Declined {
                source: PathBuf::from("/pack/notes.txt"),
                reason: "pas un son".to_owned(),
            }],
        };
        assert_eq!(
            said("porte", Ok(report)),
            "Aucun son rangé sous porte. Refusés : notes.txt (pas un son)."
        );
    }
}
