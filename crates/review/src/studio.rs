//! L'accueil, puis la fenêtre du projet choisi (SV-355).
//!
//! Lancée sans projet, la fenêtre montre l'accueil (`window/welcome.rs`).
//! Le projet choisi, ouvert ou neuf, est remis à la fabrique d'attache que
//! le binaire donne au studio ([`Launch`]) : elle lance le serveur qui le
//! servira, et y attache le client dont le studio fait une [`Window`],
//! celle qu'une ligne de commande ouvre. Aucun état global : la fabrique
//! est une valeur du studio, appelée au choix.
//!
//! **Un projet neuf est créé par le serveur de la fenêtre**, avant la
//! lecture de l'attache ([`Review::creating`]) : la fenêtre n'écrit aucun
//! fichier, pas plus qu'elle n'en ouvre.
//!
//! **Un lancement qui échoue se dit sur l'accueil**, tel que la fabrique
//! l'écrit, et l'accueil reste : rien n'est lancé.

mod lessons;
#[cfg(test)]
mod tests;

use std::fmt;
use std::path::PathBuf;
use std::sync::Arc;

use egui::Ui;

use svarog_render::FontIndex;

use crate::client::Link;
use crate::domain::{Choice, ProjectPath, Recent, Review, Start};
use crate::extension::{Bench, Found};
use crate::window::menus::Command;
use crate::window::welcome::{Welcome, Wish};
use crate::window::{Player, Reveal, Window};

/// La fabrique d'attache que le binaire donne au studio.
///
/// Le trait appartient au studio, qui l'appelle ; le binaire l'implémente,
/// et les épreuves aussi, sur le vrai serveur
/// (`cmd/svarog-mcp/tests/review/welcome.rs`).
pub trait Launch {
    /// Ce que la fabrique dit d'un lancement qui n'a pas abouti.
    type Error: fmt::Display;

    /// Lance le serveur qui servira le projet de `choice`, et y attache un
    /// client qui réveille la fenêtre à chaque réponse.
    ///
    /// # Errors
    ///
    /// Ce qui a empêché le lancement ; rien n'est alors lancé.
    fn launch(&mut self, choice: &Choice) -> Result<Link, Self::Error>;

    /// Les projets récents, relus quand on revient à l'accueil (SV-418) ;
    /// aucun par défaut.
    fn recents(&mut self) -> Vec<Recent> {
        Vec::new()
    }

    /// Retire `path` des projets récents : l'accueil l'a déjà ôté de sa
    /// liste (SV-415). Rien par défaut, pour une fabrique sans récents.
    fn forget(&mut self, path: &ProjectPath) {
        let _ = path;
    }

    /// Les extensions actives du projet que le dernier lancement sert, si
    /// le binaire en a lancé (SV-407) ; aucune par défaut.
    fn extensions(&mut self) -> Option<Bench> {
        None
    }

    /// Les extensions actives que Recharger a relues (SV-498) : celles que
    /// le prochain lancement lancera. Rien par défaut, pour une fabrique
    /// sans extensions.
    fn remount(&mut self, actives: &[Found]) {
        let _ = actives;
    }
}

/// Ce que le binaire range hors de tout projet et que la fenêtre du projet
/// lancé reçoit : la bibliothèque (SV-390), le cache des images et des
/// pics de la timeline (SV-395), et celui des affiches (SV-415).
#[derive(Debug, Clone)]
pub struct Keeps {
    /// La bibliothèque de sons et de médias.
    pub library: PathBuf,
    /// Le cache disque de l'album de la timeline.
    pub album: PathBuf,
    /// Le dossier des affiches des projets.
    pub posters: PathBuf,
    /// Les polices du poste, où la fenêtre prend celles des titres qu'elle
    /// dessine pendant la lecture (SV-470).
    pub fonts: Arc<FontIndex>,
    /// Les fournisseurs de génération, que l'onglet Générer du projet
    /// emprunte (SV-472) ; aucun, et les sources n'ont pas cet onglet.
    pub providers: Option<crate::provider::SharedProviders>,
    /// Le dossier où les chaînes gardent leurs exemples d'écriture et les
    /// préréglages de titre gardés (SV-473).
    pub writing: PathBuf,
}

/// L'accueil tant qu'aucun projet n'est lancé, puis la fenêtre du projet.
#[derive(Debug)]
pub struct Studio<L> {
    screen: Screen,
    launcher: L,
    /// Le gestionnaire de fichiers que la fenêtre du projet recevra.
    reveal: Arc<dyn Reveal>,
    /// Le lecteur que la fenêtre du projet recevra (SV-366).
    player: Arc<dyn Player>,
    /// La bibliothèque (SV-390) et l'album (SV-395) que la fenêtre du
    /// projet recevra.
    keeps: Option<Keeps>,
    /// Les dossiers de l'accueil, que son retour reprend (SV-418).
    rooms: Start,
}

/// Ce que le studio montre.
#[derive(Debug)]
enum Screen {
    // En boîte, l'un et l'autre : chacun porte assez pour que le plus petit
    // pèse le poids du plus grand.
    Welcome(Box<Welcome>),
    Montage(Box<Window>),
}

impl<L: Launch> Studio<L> {
    /// L'accueil de `start`, ses récents et ses dossiers, la fabrique
    /// `launcher`, le gestionnaire de fichiers `reveal` (SV-352) et le
    /// lecteur `player` (SV-366) que la fenêtre du projet lancé recevra.
    #[must_use]
    pub fn new(
        start: Start,
        launcher: L,
        reveal: Arc<dyn Reveal>,
        player: Arc<dyn Player>,
    ) -> Self {
        let rooms = Start {
            recents: Vec::new(),
            ..start.clone()
        };
        Self {
            screen: Screen::Welcome(Box::new(Welcome::new(start))),
            launcher,
            reveal,
            player,
            keeps: None,
            rooms,
        }
    }

    /// La bibliothèque et l'album de `keeps`, que la fenêtre du projet
    /// lancé recevra (SV-390, SV-395).
    pub fn shelve(&mut self, keeps: Keeps) {
        self.keeps = Some(keeps);
    }

    /// Les fichiers que le Convertisseur rend, importés dans le projet
    /// ouvert ; faux sur l'accueil, où ils n'ont pas de projet où aller.
    pub fn import_files(&mut self, files: &[std::path::PathBuf]) -> bool {
        match &mut self.screen {
            Screen::Montage(window) => {
                window.import_files(files);
                true
            }
            Screen::Welcome(_) => false,
        }
    }

    /// Le fichier exporté qu'on vient de demander à publier ; aucun sur
    /// l'accueil.
    pub fn take_published(&mut self) -> Option<crate::Handoff> {
        match &mut self.screen {
            Screen::Montage(window) => window.take_published(),
            Screen::Welcome(_) => None,
        }
    }

    /// Une image : l'accueil et le lancement du projet qu'il a choisi, ou
    /// la fenêtre du projet lancé.
    pub fn ui(&mut self, ui: &mut Ui) {
        let wished = match &mut self.screen {
            Screen::Welcome(welcome) => welcome.ui(ui),
            Screen::Montage(window) => {
                window.ui(ui);
                if let Some(command) = window.take_leaving() {
                    self.welcome_back(command, ui);
                }
                None
            }
        };
        match wished {
            Some(Wish::Launch(choice)) => self.launch(choice),
            Some(Wish::Forget(path)) => self.launcher.forget(&path),
            None => {}
        }
    }

    /// L'accueil à la place de la fenêtre du projet, ses récents relus, et
    /// `command`, qui l'y a ramené, menée sur lui : un panneau déplié, ou
    /// un projet récent lancé (SV-418).
    fn welcome_back(&mut self, command: Command, ui: &Ui) {
        let start = Start {
            recents: self.launcher.recents(),
            ..self.rooms.clone()
        };
        let mut welcome = Welcome::new(start);
        let wished = welcome.command(command, ui);
        self.screen = Screen::Welcome(Box::new(welcome));
        if let Some(Ok(Wish::Launch(choice))) = wished {
            self.launch(choice);
        }
    }

    /// Le serveur de `choice` lancé, et sa fenêtre à la place de
    /// l'accueil ; ou l'accueil qui dit pourquoi rien n'est lancé.
    fn launch(&mut self, choice: Choice) {
        match self.launcher.launch(&choice) {
            Ok(link) => {
                let path = choice.path().clone();
                let review = match choice {
                    Choice::Open(_) => Review::new(),
                    Choice::Create { draft, .. } => Review::creating(draft),
                };
                let reveal = Arc::clone(&self.reveal);
                let player = Arc::clone(&self.player);
                let mut window = Window::new(review, link, reveal, player);
                window.know_project(&path);
                if let Some(keeps) = &self.keeps {
                    window.shelve(keeps.library.clone());
                    window.keep_album(keeps.album.clone());
                    window.keep_poster(keeps.posters.clone(), path.clone());
                    window.draw_titles(Arc::clone(&keeps.fonts));
                    if let Some(providers) = &keeps.providers {
                        window.forge(std::rc::Rc::clone(providers), &path, &keeps.writing);
                    }
                }
                if let Some(bench) = self.launcher.extensions() {
                    window.extend(bench);
                }
                let recents = self.launcher.recents().into_iter();
                let shown = recents.filter(|recent| !recent.missing);
                window.welcome_back(shown.map(|recent| recent.path).collect());
                self.screen = Screen::Montage(Box::new(window));
            }
            Err(error) => {
                if let Screen::Welcome(welcome) = &mut self.screen {
                    welcome.tell(error.to_string());
                }
            }
        }
    }
}
