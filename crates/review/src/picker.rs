//! Le sélecteur de fichiers du bureau (SV-376) : `Parcourir…` ouvre celui
//! de GNOME, par zenity, au lieu d'un chemin à taper. Il se lance dans un
//! fil, avec un tableau d'arguments : la fenêtre continue de se dessiner
//! pendant qu'il est ouvert, et le chemin choisi arrive à une image
//! suivante.
//!
//! Sans zenity, le bouton ne fait rien de plus qu'un clic dans le vide : le
//! champ reste là pour taper le chemin, et la fenêtre n'a pas de journal
//! où le dire.

use std::path::PathBuf;
use std::process::{Command, Stdio};
use std::sync::mpsc::{self, Receiver, TryRecvError};
use std::thread;

use egui::Context;

/// Ce que le sélecteur choisit.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Pick {
    /// Un dossier.
    Folder,
    /// Un projet `.svarog`.
    Project,
    /// Une image ou une vidéo, à publier.
    Media,
    /// Un média à monter : vidéo, son ou image (SV-387).
    Rush,
    /// Un ou plusieurs sons ou images à ranger dans la bibliothèque
    /// (SV-390).
    Shelf,
    /// L'export CSV d'un réseau, à lire dans l'Analyse (SV-440).
    Export,
    /// Le fichier PNG où enregistrer l'image du moniteur (SV-448) : un
    /// nom à donner, pas un fichier à trouver.
    Still,
    /// Des exemples d'écriture d'une chaîne, `.txt` ou `.md` (SV-473).
    Writing,
    /// Un dossier de sons à ranger dans les bruitages (SV-489).
    Sounds,
    /// Le fichier de suivi d'un sujet, en JSON (SV-502).
    Track,
    /// Le dossier d'une extension à installer (SV-511).
    Extension,
    /// L'archive d'une extension à installer (SV-511).
    ExtensionArchive,
    /// Le fichier d'un paramètre de générateur, que le serveur juge (SV-513).
    Input,
}

/// Le sélecteur, et le choix qu'il attend ; `T` dit quel champ le
/// recevra.
#[derive(Debug)]
pub(crate) struct Picker<T> {
    program: PathBuf,
    pending: Option<(T, Receiver<Option<Vec<PathBuf>>>)>,
}

impl<T: Copy> Picker<T> {
    /// Le sélecteur de GNOME, par le zenity du `PATH`.
    pub(crate) fn system() -> Self {
        Self::new(PathBuf::from("zenity"))
    }

    /// Le sélecteur que `program` ouvre, avec les arguments de zenity.
    pub(crate) const fn new(program: PathBuf) -> Self {
        Self {
            program,
            pending: None,
        }
    }

    /// Vrai tant qu'un sélecteur est ouvert : un second attendrait le
    /// premier.
    pub(crate) const fn open(&self) -> bool {
        self.pending.is_some()
    }

    /// Ouvre le sélecteur de `pick`, pour le champ `slot` ; `ctx` est
    /// réveillé quand il se ferme.
    pub(crate) fn ask(&mut self, slot: T, pick: Pick, ctx: &Context) {
        if self.open() {
            return;
        }
        let (sender, choice) = mpsc::channel();
        let mut command = Command::new(&self.program);
        command
            .args(arguments(pick))
            .stdin(Stdio::null())
            .stderr(Stdio::null());
        let ctx = ctx.clone();
        thread::spawn(move || {
            let chosen = command.output().ok().and_then(|output| {
                let text = String::from_utf8(output.stdout).ok()?;
                let text = text.trim_end_matches(['\n', '\r']);
                (output.status.success() && !text.is_empty()).then(|| lines(text))
            });
            let _ = sender.send(chosen);
            ctx.request_repaint();
        });
        self.pending = Some((slot, choice));
    }

    /// Le chemin choisi et son champ, quand le sélecteur vient de se
    /// fermer sur un choix ; le premier d'un choix multiple.
    pub(crate) fn take(&mut self) -> Option<(T, PathBuf)> {
        let (slot, chosen) = self.take_all()?;
        let first = chosen.into_iter().next()?;
        Some((slot, first))
    }

    /// Les chemins choisis et leur champ, quand le sélecteur vient de se
    /// fermer sur un choix.
    pub(crate) fn take_all(&mut self) -> Option<(T, Vec<PathBuf>)> {
        let (slot, choice) = self.pending.as_ref()?;
        let slot = *slot;
        let chosen = match choice.try_recv() {
            Err(TryRecvError::Empty) => return None,
            Ok(chosen) => chosen,
            Err(TryRecvError::Disconnected) => None,
        };
        self.pending = None;
        chosen.map(|path| (slot, path))
    }
}

/// Les chemins que zenity écrit, un par ligne : `Pick::Shelf` lui donne le
/// saut de ligne pour séparateur, qu'un nom de fichier ne porte pas
/// d'ordinaire, là où son `|` par défaut se trouve dans des noms.
fn lines(text: &str) -> Vec<PathBuf> {
    let lines = text.split('\n').map(|line| line.trim_end_matches('\r'));
    lines
        .filter(|line| !line.is_empty())
        .map(PathBuf::from)
        .collect()
}

impl<T: Copy> Default for Picker<T> {
    fn default() -> Self {
        Self::system()
    }
}

/// Les exemples d'écriture d'une chaîne (SV-473), plusieurs à la fois.
const WRITING: [&str; 4] = [
    "--title=Importer des exemples d'écriture",
    "--multiple",
    "--separator=\n",
    "--file-filter=Textes | *.txt *.md",
];

/// Le fichier de suivi d'un sujet (SV-502).
const TRACK: [&str; 3] = [
    "--title=Fichier de suivi du sujet",
    "--file-filter=Suivis JSON | *.json",
    "--file-filter=Tous les fichiers | *",
];

/// Une image ou une vidéo à publier.
const MEDIA: [&str; 3] = [
    "--title=Joindre un fichier",
    "--file-filter=Images et vidéos | *.mp4 *.mov *.m4v *.webm *.mkv *.jpg *.jpeg *.png *.webp *.gif",
    "--file-filter=Tous les fichiers | *",
];

const EXTENSION_ARCHIVE: [&str; 2] = [
    "--title=Installer une extension depuis une archive",
    "--file-filter=Archives | *.zip *.tar.gz *.tgz",
];

/// Les arguments de zenity pour `pick`.
fn arguments(pick: Pick) -> Vec<&'static str> {
    let mut args = vec!["--file-selection"];
    match pick {
        Pick::Folder => args.extend(["--directory", "--title=Dossier du projet"]),
        Pick::Sounds => args.extend(["--directory", "--title=Dossier de bruitages"]),
        Pick::Extension => args.extend(["--directory", "--title=Dossier de l'extension"]),
        Pick::ExtensionArchive => args.extend(EXTENSION_ARCHIVE),
        Pick::Project => args.extend([
            "--title=Ouvrir un projet",
            "--file-filter=Projets Svarog | *.svarog",
        ]),
        Pick::Rush => args.extend([
            "--title=Importer un média",
            "--file-filter=Vidéos, sons et images | *.mp4 *.mov *.m4v *.webm *.mkv *.mp3 *.wav *.m4a *.aac *.flac *.ogg *.opus *.jpg *.jpeg *.png *.webp",
            "--file-filter=Tous les fichiers | *",
        ]),
        Pick::Shelf => args.extend([
            "--title=Ajouter à la bibliothèque",
            "--multiple",
            "--separator=\n",
            "--file-filter=Sons et images | *.mp3 *.wav *.m4a *.aac *.flac *.ogg *.opus *.jpg *.jpeg *.png *.webp *.mp4 *.mov *.webm *.mkv",
            "--file-filter=Tous les fichiers | *",
        ]),
        Pick::Still => args.extend([
            "--save",
            "--title=Enregistrer l'image",
            "--filename=image.png",
            "--file-filter=Images PNG | *.png",
        ]),
        Pick::Export => args.extend([
            "--title=Importer un export",
            "--file-filter=Exports CSV | *.csv *.tsv *.txt",
            "--file-filter=Tous les fichiers | *",
        ]),
        Pick::Writing => args.extend(WRITING),
        Pick::Track => args.extend(TRACK),
        Pick::Input => args.push("--title=Choisir un fichier"),
        Pick::Media => args.extend(MEDIA),
    }
    args
}

#[cfg(test)]
mod tests;
