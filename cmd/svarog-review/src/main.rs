//! Binaire de la fenêtre de revue (SV-240) — câblage, rien d'autre.
//!
//! `svarog-review`, sans argument, montre l'accueil (SV-355) : un projet
//! s'y crée ou s'y ouvre, puis la fenêtre s'y attache comme ci-dessous,
//! son serveur ayant pour racine le dossier du projet (`launcher.rs`). Les
//! projets récents sont gardés dans le répertoire de données de l'OS
//! (`recents.rs`).
//!
//! `svarog-review [--server <programme>] [--root <dir>]… <projet.svarog>`
//! lance `svarog-mcp` en processus enfant, lui demande d'ouvrir le projet,
//! et en montre les pistes dans une fenêtre eframe sombre, à la police du
//! poste. La fenêtre n'ouvre pas le fichier : le seul verrou posé dessus
//! est celui de l'enfant, qui le rend dès le projet lu. Sans `--server`,
//! le serveur est celui posé à côté de la fenêtre, sinon celui du `PATH`
//! (`server.rs`).
//!
//! `svarog-review --url http://127.0.0.1:7777/mcp [--token-env <VAR>]
//! [<projet.svarog>]` joint le serveur que l'agent partage (ADR 0016) : la
//! fenêtre y lit et y écrit le projet que ce processus tient, sans rien
//! lancer ni rien écrire sur le disque (`http.rs`).
//!
//! La fenêtre se ferme par sa case de fermeture : `run_native_ext` rend
//! alors la main et le processus sort par 0.

mod args;
mod conversions;
mod error;
mod extensions;
mod folder;
mod host;
mod http;
mod launcher;
mod library;
mod places;
mod private;
mod providers;
mod recents;
mod screens;
mod server;
mod tabs;
mod workspace;

use std::env;
use std::path::{self, Path};
use std::process::ExitCode;
use std::sync::Arc;
use std::time::Duration;

use eframe::egui;
use svarog_review::{Converter, Keeps, ProjectPath, Review, Runner, SystemFont};
use tokio::runtime::{Builder, Runtime};

use crate::args::Args;
use crate::error::{Error, exit_code};
use crate::folder::FileManager;
use crate::host::{Host, Pages, Server};
use crate::workspace::Workspace;

/// Ce que la sortie accorde au runtime pour rendre ses fils (voir
/// [`run`]).
const SHUTDOWN: Duration = Duration::from_secs(3);

/// Ce que la fenêtre attend la réponse d'un appel, lecture ou écriture
/// entière comprise, avant de tenir le serveur pour perdu. Cinquante fois
/// le budget d'ouverture d'un projet de 10 000 clips, 200 ms
/// (docs/INGENIERIE.md § 4.2). L'enfant est alors arrêté : un enfant qui
/// ne répondrait plus, le projet ouvert, le fermerait à l'agent jusqu'à la
/// fermeture de la fenêtre.
const PATIENCE: Duration = Duration::from_secs(10);

#[expect(
    clippy::print_stderr,
    reason = "aucun journal n'est posé : stderr est le seul canal d'une erreur"
)]
fn main() -> ExitCode {
    let Err(error) = run() else {
        return ExitCode::SUCCESS;
    };
    // Frontière (docs/INGENIERIE.md § 2.4) : l'erreur se dit une fois, ici.
    eprintln!("svarog-review : {error}");
    exit_code(&error)
}

fn run() -> Result<(), Error> {
    let args = Args::parse(env::args_os().skip(1))?;
    // Avant la fenêtre : sans police, egui n'afficherait aucun texte, et la
    // fenêtre ne pourrait pas même dire qu'elle n'en a pas.
    let font = SystemFont::detect()?;
    // Avant le runtime, pour être lâché après lui : l'enfant est arrêté
    // avant que le répertoire où il écrit ne soit retiré.
    let shelf = extensions::Shelf::read(
        &places::data_dir()?,
        places::paths()?.cache.join("extensions"),
    )
    .map_err(Error::Extensions)?;
    let (server, _workspace) = prepare(args, shelf.mount())?;
    let runtime = runtime()?;
    // Le contexte d'egui existe avant la fenêtre, pour que le serveur soit
    // lancé avant elle : un programme introuvable arrête le binaire sur
    // son constat, sans fenêtre vide. C'est ce contexte que le client
    // réveille quand une réponse attend.
    let ctx = egui::Context::default();
    // Celui qu'eframe crée lui-même ouvre chaque viewport dans sa fenêtre
    // native sur un bureau ; donné par nous, le contexte garde la valeur
    // d'egui, qui dessinerait les fenêtres détachées (SV-456) dans la
    // principale.
    ctx.set_embed_viewports(false);
    let keeps = Keeps {
        library: places::library()?,
        album: places::paths()?.cache.join("timeline"),
        posters: places::paths()?.cache.join("affiches"),
        fonts: font.fonts(),
        // Prêtés par les onglets, qui les branchent (`host.rs`).
        providers: None,
        writing: places::data_dir()?.join("ecriture"),
    };
    let pages = Pages::new(
        &places::paths()?,
        converter(runtime.handle())?,
        keeps,
        shelf,
    );
    let host = Host::new(runtime.handle(), server, &ctx, pages)?;
    let shown = eframe::run_native_ext(
        "svarog-review",
        options(),
        Some(ctx),
        Box::new(|cc| {
            svarog_review::apply(&cc.egui_ctx, font);
            Ok(Box::new(host))
        }),
    );
    // La fenêtre est partie, et son client avec elle : le serveur perd son
    // entrée et sort. L'arrêt du runtime lâche la tâche qui tient l'enfant,
    // qui est tué s'il vit encore (`kill_on_drop`, `client/child.rs` de
    // svarog-review). Le runtime ne s'arrête pas sans délai, parce que sous
    // Windows tokio lit la sortie de l'enfant sur un fil bloquant
    // (`process/windows.rs` de tokio 1.53.1), qu'un runtime lâché attend
    // sans fin : face à un serveur figé, la fenêtre fermée ne rendrait
    // jamais la main.
    runtime.shutdown_timeout(SHUTDOWN);
    shown?;
    Ok(())
}

/// La fenêtre native : assez large pour l'écran entier, médias et
/// inspecteur compris (`window.rs` de svarog-review, SV-349), où eframe
/// n'ouvrirait sinon qu'une fenêtre où seules la barre et la timeline
/// tiennent ; titrée comme une fenêtre qu'aucune lecture n'a nommée.
fn options() -> eframe::NativeOptions {
    eframe::NativeOptions {
        viewport: egui::ViewportBuilder::default()
            .with_title(Review::new().title())
            // Celui du `.desktop` (SV-368) : le bureau range la fenêtre
            // sous l'icône de Svarog.
            .with_app_id("svarog")
            .with_inner_size([1_440.0, 860.0]),
        ..eframe::NativeOptions::default()
    }
}

/// Le serveur que `args` désigne, et le répertoire de la fenêtre si elle
/// le lance. Aucun en attache HTTP : le serveur partagé journalise et garde
/// son cache chez lui. Avec une extension active dans `mount`, le serveur
/// que la fenêtre lance est servi en HTTP (SV-407).
fn prepare(args: Args, mount: extensions::Mount) -> Result<(Server, Option<Workspace>), Error> {
    match args {
        Args::Welcome(welcome) => {
            // Réservée dès l'accueil, la place garde le cache d'avant (SV-417).
            let workspace = Workspace::claim(&places::paths()?.cache)?;
            let server = Server::Welcome {
                program: server::program(welcome.server, env::current_exe()),
                dir: workspace.path().to_path_buf(),
                recents: places::recents()?,
                outside: places::outside()?,
                mount,
            };
            Ok((server, Some(workspace)))
        }
        Args::Child(child) => {
            let project = project(&child.project)?;
            let workspace = Workspace::claim(&places::paths()?.cache)?;
            let program = server::program(child.server, env::current_exe());
            let roots = conversions::roots(child.roots, &project, &places::outside()?);
            let dir = workspace.path();
            let server = if mount.any() {
                Server::Served(server::served(&program, &roots, dir, project)?)
            } else {
                Server::Child(server::server(&program, &roots, dir, project)?)
            };
            Ok((server, Some(workspace)))
        }
        Args::Http(mut shared) => {
            let project = shared.project.take().as_deref().map(project).transpose()?;
            let server = http::server(shared, project, |name| env::var_os(name))?;
            Ok((Server::Http(server), None))
        }
    }
}

/// Les conversions, par le yt-dlp du `PATH`, montrées par le gestionnaire
/// de fichiers.
fn converter(runtime: &tokio::runtime::Handle) -> Result<Converter, Error> {
    let runner = Runner::new(path::PathBuf::from("yt-dlp"), places::conversions()?);
    Ok(Converter::new(
        runner,
        Arc::new(FileManager::new(runtime.clone())),
    ))
}

/// Le projet sous forme absolue, relative au répertoire courant de la
/// fenêtre : celui que l'enfant hérite, et contre lequel il résout ses
/// racines ; le serveur partagé, lui, ne le connaît pas, et un chemin
/// relatif s'y résoudrait contre le sien.
fn project(path: &Path) -> Result<ProjectPath, Error> {
    let absolute = path::absolute(path).map_err(Error::Absolute)?;
    Ok(ProjectPath::new(absolute)?)
}

/// Un fil pour le client, à côté de celui de la fenêtre : un runtime
/// `current_thread` n'avancerait que pendant un `block_on`, et le fil
/// principal appartient à la boucle d'événements.
fn runtime() -> Result<Runtime, Error> {
    Builder::new_multi_thread()
        .worker_threads(1)
        .enable_all()
        .build()
        .map_err(Error::Runtime)
}
