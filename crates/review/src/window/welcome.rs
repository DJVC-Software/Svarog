//! L'accueil (SV-355, SV-415) : ce que la fenêtre montre tant qu'elle n'a
//! pas de projet. En tête la marque ; deux grandes actions, « Nouveau
//! projet » et « Ouvrir un projet », dont chacune déplie son panneau ; en
//! bas les projets récents, leur affiche, leur nom et leur dossier.
//!
//! **Rien n'est jamais coupé** : la page entière défile quand la fenêtre
//! est trop basse pour elle, et la colonne se resserre quand elle est trop
//! étroite.
//!
//! **Un fichier déposé s'ouvre**, où qu'il tombe sur la fenêtre et quel que
//! soit le panneau : egui rend le chemin de chaque fichier déposé, et seul
//! le premier compte. Rien ne s'ouvre ici : le choix est rendu au studio,
//! qui le fait lancer, comme le retrait d'un récent, que le binaire écrit.
//!
//! **Ce qui empêche un choix se dit tel que le domaine l'écrit**
//! (`domain/choice.rs`) : sous « Créer », éteint tant que le projet neuf
//! est refusé ; sous les actions, pour un lancement que la fabrique
//! refuse (`studio.rs`).

mod create;
mod head;
mod menu;
mod open;
mod presets;
mod recents;
#[cfg(test)]
mod tests;
mod words;

use std::path::{Path, PathBuf};

use egui::{CentralPanel, RichText, ScrollArea, Ui};

use super::style::{self, TOLD};
use crate::domain::{Cadence, Choice, ChoiceError, Format, ProjectPath, Recent, Start};
use crate::picker::{Pick, Picker};
use recents::Posters;

/// La largeur de la colonne, au plus, en points.
const COLUMN: f32 = 920.0;
/// La marge autour de la colonne.
const MARGIN: f32 = 16.0;
/// L'écart entre deux blocs de la page.
const GAP: f32 = 16.0;

/// Ce que l'accueil demande au studio.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) enum Wish {
    /// Lancer ce projet.
    Launch(Choice),
    /// Retirer ce projet des récents.
    Forget(ProjectPath),
}

/// Ce qu'une image de l'accueil demande : un vœu, ou ce qui l'empêche.
type Asked = Option<Result<Wish, ChoiceError>>;

/// Le panneau déplié sous les deux actions.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Panel {
    Create,
    Open,
}

/// L'accueil : ce qui est tapé et choisi dans ses champs, les récents, et
/// ce que le dernier choix laisse à dire.
#[derive(Debug)]
pub(crate) struct Welcome {
    name: String,
    /// Le nom proposé, et le dossier pour lequel il l'a été : changé de
    /// dossier, un nom que personne n'a touché se repropose.
    proposed: (String, String),
    folder: String,
    file: String,
    format: Format,
    cadence: Cadence,
    recents: Vec<Recent>,
    home: Option<PathBuf>,
    posters: Posters,
    search: String,
    panel: Option<Panel>,
    /// Le panneau dont le premier champ prend le focus à l'image qui vient.
    focus: Option<Panel>,
    said: Option<String>,
    /// Le sélecteur de fichiers du bureau (SV-376), et le champ qu'il sert.
    picker: Picker<Pick>,
}

impl Welcome {
    /// L'accueil de `start` : le dossier du dernier projet proposé, sinon
    /// celui des vidéos ; le panneau du projet neuf déplié s'il n'y a aucun
    /// récent à rouvrir.
    pub(crate) fn new(start: Start) -> Self {
        let Start {
            recents,
            videos,
            home,
            posters,
        } = start;
        let last = recents.iter().find(|recent| !recent.missing);
        let folder = last
            .map(|recent| recent.path.folder().to_path_buf())
            .or(videos)
            .or_else(|| home.clone())
            .map(|folder| folder.display().to_string())
            .unwrap_or_default();
        let panel = recents.is_empty().then_some(Panel::Create);
        let mut welcome = Self {
            name: String::new(),
            proposed: (String::new(), String::new()),
            folder,
            file: String::new(),
            format: Format::default(),
            cadence: Cadence::default(),
            recents,
            home,
            posters: Posters::new(posters),
            search: String::new(),
            panel,
            focus: None,
            said: None,
            picker: Picker::system(),
        };
        welcome.propose();
        welcome
    }

    /// Une image de l'accueil ; ce qu'on y a choisi, s'il y a quelque
    /// chose. Un fichier déposé l'emporte sur un clic de la même image.
    pub(crate) fn ui(&mut self, ui: &mut Ui) -> Option<Wish> {
        let dropped: Option<PathBuf> = ui.ctx().input(|input| {
            let first = input.raw.dropped_files.first();
            first.map(|file| file.path().to_path_buf())
        });
        let picked = self.picked();
        let commanded = self.menus(ui);
        self.propose();
        let clicked = CentralPanel::default()
            .show(ui, |ui| {
                ScrollArea::vertical()
                    .auto_shrink([false, false])
                    .show(ui, |ui| self.column(ui))
                    .inner
            })
            .inner;
        let dropped = dropped.map(|path| Choice::project(&path).map(Wish::Launch));
        self.settle(dropped.or(picked).or(commanded).or(clicked)?)
    }

    /// Ce que l'accueil fait d'un vœu : le retrait d'un récent l'ôte de la
    /// liste ; un refus se dit.
    fn settle(&mut self, asked: Result<Wish, ChoiceError>) -> Option<Wish> {
        match asked {
            Ok(Wish::Forget(path)) => {
                self.recents.retain(|recent| recent.path != path);
                Some(Wish::Forget(path))
            }
            Ok(wish) => {
                self.said = None;
                Some(wish)
            }
            Err(refused) => {
                self.said = Some(refused.to_string());
                None
            }
        }
    }

    /// Le nom proposé, « Sans titre N », repris pour le dossier tapé tant
    /// qu'on n'a pas touché au nom.
    fn propose(&mut self) {
        let (name, folder) = &self.proposed;
        if *folder == self.folder || *name != self.name {
            return;
        }
        let typed = PathBuf::from(self.folder.trim());
        let name = words::untitled(&typed, Path::exists);
        self.name.clone_from(&name);
        self.proposed = (name, self.folder.clone());
    }

    /// Ce que le sélecteur vient de rendre : un dossier va dans son champ ;
    /// un projet choisi s'ouvre, comme un projet déposé.
    fn picked(&mut self) -> Asked {
        match self.picker.take()? {
            (Pick::Folder, path) => {
                self.folder = path.to_string_lossy().into_owned();
                None
            }
            (_, path) => Some(Choice::project(&path).map(Wish::Launch)),
        }
    }

    /// Dit `said`, ce qui a empêché le lancement du projet choisi.
    pub(crate) fn tell(&mut self, said: String) {
        self.said = Some(said);
    }

    /// La page, dans une colonne centrée.
    fn column(&mut self, ui: &mut Ui) -> Asked {
        let room = ui.available_width() - 2.0 * MARGIN;
        let width = COLUMN.min(room).max(240.0);
        let margin = ((ui.available_width() - width) / 2.0).max(0.0);
        ui.horizontal_top(|ui| {
            ui.add_space(margin);
            ui.vertical(|ui| {
                ui.set_width(width);
                ui.add_space(MARGIN * 2.0);
                let asked = self.page(ui);
                ui.add_space(MARGIN * 2.0);
                asked
            })
            .inner
        })
        .inner
    }

    /// La marque, les deux actions, ce qui a été refusé, le panneau
    /// déplié, puis les récents.
    fn page(&mut self, ui: &mut Ui) -> Asked {
        head::brand(ui);
        ui.add_space(GAP);
        if let Some(asked) = head::actions(ui, self.panel) {
            self.panel = (self.panel != Some(asked)).then_some(asked);
            self.focus = self.panel;
        }
        if let Some(said) = &self.said {
            ui.add_space(GAP / 2.0);
            ui.label(RichText::new(said).color(TOLD));
        }
        let asked = match self.panel {
            Some(panel) => {
                ui.add_space(GAP / 2.0);
                style::card().show(ui, |ui| self.unfolded(ui, panel)).inner
            }
            None => None,
        };
        ui.add_space(GAP * 2.0);
        let reopened = recents::list(ui, self);
        asked.or(reopened)
    }

    /// Le panneau `panel`, de toute la largeur.
    fn unfolded(&mut self, ui: &mut Ui, panel: Panel) -> Asked {
        ui.set_width(ui.available_width());
        let focus = self.focus.take() == Some(panel);
        let launched = match panel {
            Panel::Create => create::panel(ui, self, focus),
            Panel::Open => open::panel(ui, self, focus),
        };
        launched.map(|asked| asked.map(Wish::Launch))
    }
}

/// `Parcourir…`, éteint tant qu'un sélecteur est ouvert ; vrai s'il vient
/// d'être cliqué.
fn browse(ui: &mut Ui, picker: &Picker<Pick>) -> bool {
    ui.add_enabled(!picker.open(), egui::Button::new("Parcourir…"))
        .clicked()
}

/// Le nom du fichier de `path`, sans son extension ; le chemin entier s'il
/// n'en a pas.
fn stem(path: &ProjectPath) -> &str {
    let file = Path::new(path.as_str());
    file.file_stem()
        .and_then(|stem| stem.to_str())
        .unwrap_or(path.as_str())
}
