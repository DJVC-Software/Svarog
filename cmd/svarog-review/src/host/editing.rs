//! La page de Montage : la fenêtre attachée au serveur que la ligne de
//! commande désigne, ou l'accueil ; ce qu'elle reçoit des onglets à chaque
//! image, et les fichiers convertis qu'elle importe.

use std::path::PathBuf;
use std::sync::Arc;

use eframe::egui;
use svarog_review::{
    Bench, FfmpegPlayer, Found, HttpServer, Keeps, Player, Reveal, Review, Session, Speaker,
    Studio, Tabs, Window, attach_child, attach_http, attach_served,
};
use tokio::runtime::Handle;

use super::Server;
use crate::Error;
use crate::extensions::Mount;
use crate::folder::FileManager;
use crate::launcher::Launcher;

/// La page de Montage, en boîte : l'une et l'autre portent assez pour que
/// la plus petite pèse le poids de la plus grande.
pub(super) enum Editing {
    /// La fenêtre d'un projet que la ligne de commande nomme, ou du projet
    /// que le serveur partagé tient.
    Window(Box<Window>),
    /// L'accueil, puis la fenêtre du projet qu'on y choisit.
    Studio(Box<Studio<Launcher>>),
}

impl Editing {
    /// La page de Montage de `server` ; la bibliothèque et l'album de
    /// `keeps`, et les extensions de `mount` lancées pour le projet.
    pub(super) fn new(
        runtime: &Handle,
        server: Server,
        ctx: &egui::Context,
        (keeps, mount, project): (Keeps, Mount, Option<svarog_review::ProjectPath>),
    ) -> Result<Self, Error> {
        let files: Arc<dyn Reveal> = Arc::new(FileManager::new(runtime.clone()));
        let player: Arc<dyn Player> = Arc::new(player());
        let (link, bench) = match server {
            Server::Child(child) => (attach_child(runtime, child, ctx.clone())?.link, None),
            Server::Served(own) => {
                let attached = attach_served(runtime, own, ctx.clone())?;
                (attached.link, mount.bench(runtime, attached.session, ctx))
            }
            Server::Http(shared) => {
                let session = shared_session(&shared);
                let link = attach_http(runtime, shared, ctx.clone())?;
                (link, mount.bench(runtime, session, ctx))
            }
            Server::Welcome {
                program,
                dir,
                recents,
                outside,
                mount,
            } => {
                let start = recents.start(keeps.posters.clone());
                let launcher = Launcher {
                    runtime: runtime.clone(),
                    program,
                    dir,
                    ctx: ctx.clone(),
                    recents,
                    outside,
                    mount,
                    bench: None,
                };
                let mut studio = Studio::new(start, launcher, files, player);
                studio.shelve(keeps);
                return Ok(Self::Studio(Box::new(studio)));
            }
        };
        let window = Window::new(Review::new(), link, files, player);
        let window = furnished(window, (keeps, project), bench);
        Ok(Self::Window(Box::new(window)))
    }
}

/// Le projet que `server` fait lire, s'il le nomme : là où l'onglet
/// Générer garde son fil (SV-472).
pub(super) fn project_of(server: &Server) -> Option<svarog_review::ProjectPath> {
    match server {
        Server::Child(child) => Some(child.project.clone()),
        Server::Served(own) => Some(own.project.clone()),
        Server::Http(shared) => shared.project.clone(),
        Server::Welcome { .. } => None,
    }
}

/// `window`, avec la bibliothèque et l'album de `keeps`, les extensions
/// de `bench`, et l'onglet Générer de `project` s'il est nommé (SV-472).
fn furnished(
    mut window: Window,
    (keeps, project): (Keeps, Option<svarog_review::ProjectPath>),
    bench: Option<Bench>,
) -> Window {
    if let Some(project) = &project {
        window.know_project(project);
    }
    if let (Some(providers), Some(project)) = (&keeps.providers, &project) {
        window.forge(std::rc::Rc::clone(providers), project, &keeps.writing);
    }
    window.shelve(keeps.library);
    window.keep_album(keeps.album);
    if let Some(bench) = bench {
        window.extend(bench);
    }
    window
}

/// Ce que les extensions reçoivent du serveur partagé de l'agent : son
/// point, son jeton, et le projet que la ligne nomme, s'il en nomme un.
fn shared_session(shared: &HttpServer) -> Session {
    Session {
        server: shared.url.as_str().to_owned(),
        token: shared.token.clone(),
        project: shared
            .project
            .as_ref()
            .map(|project| project.as_str().to_owned())
            .unwrap_or_default(),
    }
}

impl Editing {
    /// Ce que Diffusion apprend au montage : les constats des posts, qui
    /// ne se recalculent que si Diffusion a relevé ou étiqueté
    /// entre-temps, les noms des comptes, chaînes de l'écriture
    /// (SV-473), et les courbes de rétention des posts publiés (SV-464).
    pub(super) fn learn(&mut self, tabs: &mut Tabs) {
        let (lessons, channels) = (tabs.lessons(), tabs.channels());
        let curves = tabs.curves();
        match self {
            Self::Window(window) => {
                window.learn(lessons);
                window.know_channels(channels);
                window.know_curves(&curves);
            }
            Self::Studio(studio) => {
                studio.learn(lessons);
                studio.know_channels(channels);
                studio.know_curves(&curves);
            }
        }
    }

    /// Les extensions `actives` relancées, sans relancer la fenêtre
    /// (SV-498) : celles du projet ouvert, et celles que l'accueil lancera.
    pub(super) fn reload_extensions(&mut self, actives: Vec<Found>) {
        match self {
            Self::Window(window) => window.reload_extensions(actives),
            Self::Studio(studio) => studio.reload_extensions(actives),
        }
    }

    /// Les fichiers convertis, importés dans le projet ouvert ; faux sur
    /// l'accueil, où ils attendent.
    pub(super) fn import_files(&mut self, files: &[PathBuf]) -> bool {
        match self {
            Self::Window(window) => {
                window.import_files(files);
                true
            }
            Self::Studio(studio) => studio.import_files(files),
        }
    }
}

/// Le lecteur du montage (SV-366) : le `ffmpeg` et le `ffplay` du `PATH`,
/// comme le Convertisseur prend son `yt-dlp`. Le poste de la fenêtre est
/// celui qui lit le fichier que son serveur a rendu.
fn player() -> FfmpegPlayer {
    FfmpegPlayer::new(
        PathBuf::from("ffmpeg"),
        Speaker::ffplay(PathBuf::from("ffplay")),
    )
}
