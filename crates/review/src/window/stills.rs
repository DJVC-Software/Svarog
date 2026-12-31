//! « Enregistrer l'image… » et « Copier les chapitres » (SV-448), du menu
//! Fichier comme du clic droit sur le moniteur (`monitor/menu.rs`).
//!
//! **Le chemin choisi attend que le bureau soit libre** : le sélecteur
//! rend son choix à une image suivante, et l'image ne part que quand
//! aucun appel n'est en vol ; d'ici là, il reste dans le sélecteur.
//! L'instant est celui de la tête de lecture au moment du choix.
//!
//! **Un nom sans extension prend `.png`** : le sélecteur de GNOME rend le
//! nom tapé tel quel, et le serveur écrit du PNG quoi qu'il s'appelle.
//!
//! **Un seul avertissement se lit dans la barre**, le premier, avec le
//! nombre des autres ; tous au survol.

use std::path::PathBuf;

use egui::{Context, RichText, Ui};
use svarog_timeline::ChapterWarning;

use super::Window;
use super::style::{MUTED, TOLD};
use crate::domain::{Call, Note, Phase};
use crate::picker::Pick;

impl Window {
    /// L'image de la tête de lecture, à écrire au fichier que le sélecteur
    /// vient de rendre, si le bureau est libre.
    pub(super) fn save_picked(&mut self) -> Option<Call> {
        let free = matches!(self.review.phase(), Phase::Attached(desk) if !desk.busy());
        if !free {
            return None;
        }
        let ((), picked) = self.stills.take()?;
        self.review.save_still(self.sight.playhead, named(picked))
    }

    /// Le sélecteur du fichier où enregistrer l'image, ouvert ; aucun
    /// appel avant son choix.
    pub(super) fn pick_still(&mut self, ctx: &Context) -> Option<Call> {
        self.stills.ask((), Pick::Still, ctx);
        None
    }

    /// Les chapitres de la scène dans le presse-papiers de `ctx` ; aucun
    /// appel : la scène les porte.
    pub(super) fn copy_chapters(&mut self, ctx: &Context) -> Option<Call> {
        if let Some(text) = self.review.copy_chapters() {
            ctx.copy_text(text);
        }
        None
    }
}

/// `picked`, avec `.png` s'il n'a pas d'extension.
fn named(picked: PathBuf) -> PathBuf {
    if picked.extension().is_some() {
        picked
    } else {
        picked.with_extension("png")
    }
}

/// Ce que `note` laisse à dire, sous la barre.
pub(super) fn noted(ui: &mut Ui, note: &Note) {
    match note {
        Note::Saved(path) => {
            let name = path.file_name().map_or_else(
                || path.display().to_string(),
                |name| name.to_string_lossy().into_owned(),
            );
            ui.label(RichText::new(format!("Image enregistrée : {name}")).color(MUTED));
        }
        Note::Chapters { count, warnings } => {
            ui.label(RichText::new(format!("{count} chapitres copiés")).color(MUTED));
            warned(ui, warnings);
        }
    }
}

/// Le premier de `warnings` et le nombre des autres, sur une ligne de la
/// barre ; tous au survol. Un par chapitre trop court ne tiendrait pas
/// dans la barre d'un montage découpé finement.
fn warned(ui: &mut Ui, warnings: &[ChapterWarning]) {
    let Some(first) = warnings.first() else {
        return;
    };
    let others = warnings.len() - 1;
    let shown = if others == 0 {
        first.to_string()
    } else {
        format!("{first} (+{others})")
    };
    let all: Vec<String> = warnings.iter().map(ToString::to_string).collect();
    let label = ui.label(RichText::new(shown).color(TOLD));
    label.on_hover_text(all.join("\n"));
}

#[cfg(all(test, unix))]
impl Window {
    /// Le sélecteur de « Enregistrer l'image… » remplacé par `program`,
    /// qu'une épreuve fait répondre à la place de zenity.
    pub(super) fn save_with(&mut self, program: PathBuf) {
        self.stills = crate::picker::Picker::new(program);
    }
}

#[cfg(test)]
mod tests {
    use std::path::PathBuf;

    use super::named;

    #[test]
    fn a_name_without_extension_takes_png_and_one_with_keeps_it() {
        assert_eq!(
            named(PathBuf::from("/a/vignette")),
            PathBuf::from("/a/vignette.png")
        );
        assert_eq!(named(PathBuf::from("/a/v.jpg")), PathBuf::from("/a/v.jpg"));
    }
}
