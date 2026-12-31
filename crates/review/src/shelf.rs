//! La bibliothèque sur le disque (SV-390) : un dossier par catégorie sous
//! la racine que le binaire crée au lancement, et donne aussi pour racine
//! à chaque serveur qu'il lance, sans quoi `media_import` refuserait ses
//! fichiers, « hors des racines autorisées ».
//!
//! Ce module tient ce que le panneau montre et fait hors du serveur : la
//! catégorie montrée et la recherche, la liste relue du disque
//! (`scan.rs`), les durées (`probe.rs`), l'écoute (`listen.rs`) et la copie
//! de fichiers choisis (`copy.rs`), et le rangement d'un dossier de sons
//! dans les bruitages (`folder.rs`). La pose au projet est un appel, que la
//! fenêtre fait (`domain/shelf.rs`).
//!
//! **La liste se relit d'elle-même**, toutes les [`RESCAN`] secondes que
//! le panneau est montré, au changement de catégorie et après une copie :
//! un son posé dans le dossier par le gestionnaire de fichiers paraît sans
//! clic. Relire un dossier coûte une lecture de répertoire ; seules les
//! durées nouvelles se sondent.

mod copy;
mod effects;
mod folder;
mod listen;
mod probe;
mod scan;

use std::path::{Path, PathBuf};
use std::sync::mpsc::Receiver;

use egui::Context;

use crate::domain::Shelf;
use crate::picker::{Pick, Picker};
use listen::Listener;
use probe::Durations;

/// Le délai entre deux relectures d'une catégorie montrée, en secondes.
const RESCAN: f32 = 2.0;

/// Une ligne de la liste : le fichier, son nom sans extension, que la
/// ligne montre, et entier, que son survol donne ; sa durée si elle est lue.
/// Un bruitage porte aussi le nom sous lequel il se range (SV-476).
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct Entry {
    pub(crate) path: PathBuf,
    pub(crate) name: String,
    pub(crate) group: Option<String>,
    pub(crate) file: String,
    pub(crate) duration: Option<String>,
}

/// La bibliothèque et ce que son panneau en tient d'une image à l'autre.
#[derive(Debug)]
pub(crate) struct Shelves {
    root: PathBuf,
    /// Vrai si le panneau de gauche montre la bibliothèque plutôt que les
    /// médias du projet.
    pub(crate) open: bool,
    /// La catégorie montrée.
    pub(crate) shelf: Shelf,
    /// La recherche tapée.
    pub(crate) query: String,
    files: Vec<PathBuf>,
    /// Les bruitages relus, rangés par nom ; vide hors de leur catégorie.
    effects: Vec<effects::Listed>,
    filling: effects::Filling,
    /// L'heure d'egui de la dernière relecture ; `None` pour relire.
    scanned: Option<f64>,
    durations: Durations,
    listener: Listener,
    picker: Picker<Shelf>,
    copying: Option<Receiver<Vec<String>>>,
    /// « Ajouter un dossier… » des bruitages (SV-489).
    pub(crate) folder: folder::Folder,
    /// Ce que le dernier geste laisse à dire.
    pub(crate) told: Option<String>,
}

impl Shelves {
    /// La bibliothèque sous `root`, lue par le ffprobe et écoutée par le
    /// ffplay du `PATH`, garnie par zenity.
    pub(crate) fn new(root: PathBuf) -> Self {
        Self {
            root,
            open: false,
            shelf: Shelf::default(),
            query: String::new(),
            files: Vec::new(),
            effects: Vec::new(),
            filling: effects::Filling::default(),
            scanned: None,
            durations: Durations::new(PathBuf::from("ffprobe")),
            listener: Listener::new(PathBuf::from("ffplay")),
            picker: Picker::system(),
            copying: None,
            folder: folder::Folder::default(),
            told: None,
        }
    }

    /// Le dossier de la catégorie montrée.
    pub(crate) fn folder(&self) -> PathBuf {
        self.root.join(self.shelf.folder())
    }

    /// Les lignes que la recherche garde, la liste relue si son heure est
    /// venue, les copies finies et les choix du sélecteur reçus.
    pub(crate) fn entries(&mut self, ctx: &Context) -> Vec<Entry> {
        self.settle(ctx);
        let now = ctx.input(|input| input.time);
        if self
            .scanned
            .is_none_or(|then| now - then >= f64::from(RESCAN))
        {
            self.rescan(ctx);
            self.scanned = Some(now);
        }
        ctx.request_repaint_after_secs(RESCAN);
        if self.shelf == Shelf::Effects {
            return self.effect_entries();
        }
        let kept = self
            .files
            .iter()
            .filter(|path| scan::matches(path, &self.query));
        let kept: Vec<PathBuf> = kept.cloned().collect();
        kept.into_iter()
            .map(|path| Entry {
                name: scan::title(&path),
                file: scan::name(&path),
                group: None,
                duration: self.durations.shown(&path),
                path,
            })
            .collect()
    }

    /// `category` montrée, sa liste relue à l'image suivante.
    pub(crate) fn show(&mut self, category: Shelf) {
        if category != self.shelf {
            self.shelf = category;
            self.scanned = None;
        }
    }

    /// Le son qui joue ; `path` lancé, ou arrêté s'il jouait.
    pub(crate) fn listening(&mut self, toggled: Option<&Path>) -> Option<PathBuf> {
        if let Some(path) = toggled {
            self.listener.toggle(path);
        }
        self.listener.playing().map(Path::to_path_buf)
    }

    /// Le sélecteur ouvert sur des fichiers à ranger dans la catégorie
    /// montrée.
    pub(crate) fn pick(&mut self, ctx: &Context) {
        self.picker.ask(self.shelf, Pick::Shelf, ctx);
    }
}

impl Shelves {
    /// La catégorie montrée relue du disque, ses durées demandées.
    fn rescan(&mut self, ctx: &Context) {
        let folder = self.folder();
        if self.shelf == Shelf::Effects {
            self.effects = effects::listed(&folder);
            self.files = self
                .effects
                .iter()
                .map(|sound| sound.path.clone())
                .collect();
        } else {
            self.effects.clear();
            self.files = scan::files(&folder);
        }
        self.durations.ask(&self.files, ctx);
    }

    /// Les bruitages que la recherche garde, par nom ou par fichier.
    fn effect_entries(&mut self) -> Vec<Entry> {
        let query = self.query.trim().to_lowercase();
        let kept: Vec<effects::Listed> = self
            .effects
            .iter()
            .filter(|sound| {
                sound.group.to_lowercase().contains(&query) || scan::matches(&sound.path, &query)
            })
            .cloned()
            .collect();
        kept.into_iter()
            .map(|sound| Entry {
                path: sound.path.clone(),
                name: sound.title.clone(),
                group: Some(sound.group.clone()),
                file: scan::name(&sound.path),
                duration: self.durations.shown(&sound.path),
            })
            .collect()
    }

    /// Les fichiers choisis copiés dans la catégorie d'où le sélecteur
    /// s'est ouvert ; la copie finie relit la liste et dit ce qui n'est
    /// pas entré.
    fn settle(&mut self, ctx: &Context) {
        if self.shelf == Shelf::Effects
            && let Some(done) = self.filling.poll(&self.folder(), ctx)
        {
            self.scanned = None;
            self.told = done
                .err()
                .map(|why| format!("Bruitages non générés : {why}"));
        }
        let effects = self.root.join(Shelf::Effects.folder());
        if let Some(told) = self.folder.poll(&effects, ctx) {
            self.scanned = None;
            self.told = Some(told);
        }
        if let Some((shelf, chosen)) = self.picker.take_all() {
            let dir = self.root.join(shelf.folder());
            self.copying = Some(copy::copy(chosen, dir, ctx));
            self.told = Some("Copie en cours…".to_owned());
        }
        let Some(failed) = self.copying.as_ref().and_then(|done| done.try_recv().ok()) else {
            return;
        };
        self.copying = None;
        self.scanned = None;
        self.told = (!failed.is_empty()).then(|| format!("Non copiés : {}", failed.join(", ")));
    }
}
