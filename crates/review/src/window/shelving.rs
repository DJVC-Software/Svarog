//! Ce que la fenêtre fait de la bibliothèque (SV-390) : la recevoir du
//! binaire, faire entrer un de ses fichiers au projet puis le poser, et
//! montrer l'un de ses dossiers.
//!
//! **Le fichier part comme un dépôt** (`files.rs`) : il attend que la
//! fenêtre soit libre, puis `media_import` l'importe. La pose attend la
//! réponse : à la première image où rien n'attend plus de partir, où
//! aucun appel n'est en vol et aucun geste n'est tenu, la scène relue
//! porte le média, et son insertion est proposée comme celle d'un média
//! porté de la liste. Un import refusé laisse la scène sans lui : rien ne
//! se pose, et le refus se lit dans la barre comme celui d'un dépôt.
//!
//! **La tête de lecture est celle du geste** : déplacée pendant l'import,
//! elle ne déplace pas la pose.

use std::path::{Path, PathBuf};

use svarog_timeline::Timecode;

use super::Window;
use crate::domain::{Call, Dropped, Phase, Shelf, Shelved, TrackId};
use crate::shelf::Shelves;

/// Ce que la bibliothèque dit d'une pose que rien ne reçoit.
const UNLAID: &str = "Non posé : aucune piste ouverte ne le reçoit.";

impl Window {
    /// La bibliothèque sous `root`, que le binaire a créée ; sans elle, le
    /// panneau de gauche ne montre que les médias du projet.
    pub fn shelve(&mut self, root: PathBuf) {
        self.shelves = Some(Shelves::new(root));
    }

    /// Le sélecteur de « Ajouter un dossier… » des bruitages remplacé par
    /// `program`, qu'une épreuve fait répondre à la place de zenity
    /// (SV-489) ; rien sans bibliothèque.
    pub fn pick_sound_folders_with(&mut self, program: PathBuf) {
        if let Some(shelves) = &mut self.shelves {
            shelves.folder.pick_with(program);
        }
    }

    /// `file`, de la catégorie `category`, mis à l'import, et sa pose en
    /// attente : à la tête de lecture, ou sur la piste et à l'instant de
    /// `place` s'il a été glissé (SV-393).
    pub(super) fn shelve_file(
        &mut self,
        file: &Path,
        category: Shelf,
        place: Option<(TrackId, Timecode)>,
    ) {
        let dropped = Dropped::new(file);
        let (track, at) =
            place.map_or((None, self.sight.playhead), |(track, at)| (Some(track), at));
        self.laying = Some(Shelved {
            shelf: category,
            name: dropped.name.clone(),
            at,
            track,
        });
        self.dropped.push(dropped);
        if let Some(shelves) = &mut self.shelves {
            shelves.told = None;
        }
    }

    /// Le dossier `folder` montré par le gestionnaire de fichiers.
    pub(super) fn reveal_shelf(&mut self, folder: &Path) {
        let refused = self.reveal.reveal(folder).err();
        if let Some(shelves) = &mut self.shelves {
            shelves.told = refused.map(|error| format!("Dossier non ouvert : {error}"));
        }
    }

    /// L'insertion du fichier importé, une fois la scène relue ; `None`
    /// tant qu'elle attend, ou si rien ne la reçoit.
    pub(super) fn lay(&mut self) -> Option<Call> {
        self.laying.as_ref()?;
        let Phase::Attached(desk) = self.review.phase() else {
            return None;
        };
        if !self.dropped.is_empty() || desk.busy() || self.hand.holding() {
            return None;
        }
        let shelved = self.laying.take()?;
        let edit = shelved.edit(desk.scene(), self.hand.selected());
        let entered = desk
            .scene()
            .facts()
            .media
            .iter()
            .any(|medium| medium.name.as_deref() == Some(shelved.name.as_str()));
        if edit.is_none()
            && entered
            && let Some(shelves) = &mut self.shelves
        {
            shelves.told = Some(UNLAID.to_owned());
        }
        self.review.propose(edit?)
    }
}
