//! Binaire du serveur MCP de Svarog — câblage des dépendances, rien d'autre.
//!
//! stdout est le transport stdio (docs/INGENIERIE.md § 2.6) : rien d'autre
//! n'y écrit, jamais, et le transport HTTP n'y écrit rien non plus. Le
//! journal va sur stderr par `platform::log`. La fabrique du moteur de
//! synthèse que la configuration nomme se câble dans `synthesizer`, le
//! service du projet dans `project`, le moteur de rendu dans `render`, le
//! transport HTTP et sa porte dans `http`.

mod args;
mod effects;
mod generator;
mod generators;
mod http;
mod kit;
mod poste;
pub mod project;
pub mod render;
pub mod synthesizer;
mod transcriber;

use std::path::PathBuf;
use std::process::ExitCode;
use std::sync::Arc;

use rmcp::ServiceExt;
use rmcp::service::ServerInitializeError;
use rmcp::transport::stdio;
use svarog_mcp::{Roots, RootsError, SchemaError, SfxLibrary, SvarogServer};
use svarog_platform::config::{self, Config, Sources};
use svarog_platform::log;
use svarog_platform::paths::{self, Paths};
use svarog_project::PathGuard;

use crate::args::{Args, Transport};
use crate::http::Gate;
use crate::poste::Poste;

/// Ce qui arrête le binaire, avant ou pendant le service.
#[derive(Debug, thiserror::Error)]
enum Error {
    #[error("{0}")]
    Args(#[from] args::Error),
    #[error("{0}")]
    TokenRequired(#[from] http::TokenRequired),
    #[error("{0}")]
    Roots(#[from] RootsError),
    #[error("charger la configuration : {0}")]
    Config(#[from] config::Error),
    #[error("initialiser le journal : {0}")]
    Log(#[from] log::Error),
    #[error("résoudre les répertoires : {0}")]
    Paths(#[from] paths::Error),
    #[error("câbler le service du projet : {0}")]
    Project(#[from] svarog_media::Error),
    #[error("publier les outils : {0}")]
    Schema(#[from] SchemaError),
    // En boîte : la variante pèse plus de 300 octets, l'enum les porterait
    // tous.
    #[error("ouvrir la session MCP : {0}")]
    Initialize(#[from] Box<ServerInitializeError>),
    #[error("la tâche du serveur s'est arrêtée en erreur : {0}")]
    Join(#[from] tokio::task::JoinError),
    #[error("transport HTTP : {0}")]
    Http(#[from] http::Error),
    #[error("{0}")]
    Kit(#[from] kit::Error),
    #[error("{0}")]
    Manage(#[from] kit::manage::Error),
}

impl Error {
    // 2 pour la ligne de commande, comme les shells et clap ; 1 pour le reste.
    fn exit_code(&self) -> ExitCode {
        // Une source ou un nom qui n'existent pas se corrigent sur la
        // ligne ; un manifeste refusé ou un git qui échoue, non (SV-511).
        if let Self::Manage(error) = self {
            return if error.usage() {
                ExitCode::from(2)
            } else {
                ExitCode::FAILURE
            };
        }
        match self {
            // `--root` est une décision d'opérateur sur la ligne de
            // commande : une racine absente s'y corrige, pas dans la
            // configuration. Une adresse hors de la boucle locale sans
            // jeton se corrige de même, sur la ligne de commande ou dans
            // l'environnement de son lancement.
            Self::Args(_)
            | Self::TokenRequired(_)
            | Self::Roots(_)
            | Self::Kit(kit::Error::Usage(_) | kit::Error::Name(_)) => ExitCode::from(2),
            Self::Config(_)
            | Self::Log(_)
            | Self::Paths(_)
            | Self::Project(_)
            | Self::Schema(_)
            | Self::Initialize(_)
            | Self::Join(_)
            | Self::Http(_)
            | Self::Kit(kit::Error::Exists(_) | kit::Error::Write { .. })
            | Self::Manage(_) => ExitCode::FAILURE,
        }
    }
}

#[tokio::main]
#[expect(
    clippy::print_stderr,
    reason = "avant `log::init`, stderr brut est le seul canal d'une erreur"
)]
async fn main() -> ExitCode {
    let Err(error) = run().await else {
        return ExitCode::SUCCESS;
    };
    // Frontière (docs/INGENIERIE.md § 2.4) : l'erreur se dit une fois, ici.
    // Une fois l'abonné posé, elle suit le format du journal (JSON hors
    // terminal) ; avant, une ligne brute sur stderr, qui n'est jamais stdout.
    if tracing::dispatcher::has_been_set() {
        tracing::error!(%error, "arrêt du serveur MCP");
    } else {
        eprintln!("svarog-mcp : {error}");
    }
    error.exit_code()
}

async fn run() -> Result<(), Error> {
    let raw: Vec<std::ffi::OsString> = std::env::args_os().skip(1).collect();
    // `extension new` (SV-498) écrit un squelette, `extension install`,
    // `list`, `update`, `remove` (SV-511) et `catalogue` (SV-529) gèrent le dossier des
    // extensions, et rendent la main : aucun serveur ne se lance.
    if let Some((first, rest)) = raw.split_first()
        && first == "extension"
    {
        return extension(rest);
    }
    let args = Args::parse(raw)?;
    // Avant tout le reste : une adresse que la porte refuse n'a rien à
    // câbler, et rien ne s'y lie (SV-166).
    let listening = match args.transport {
        Transport::Stdio => None,
        Transport::Http(addr) => Some((addr, Gate::open(addr, &environment())?)),
    };
    // Avant la configuration : une racine qu'on ne peut pas poser est une
    // erreur de ligne de commande, et le serveur ne sert pas une borne
    // qu'il ne tient pas (docs/INGENIERIE.md § 7). Le dossier provisoire
    // du système s'y ajoute pour les seules sorties (SV-491).
    let roots = Arc::new(Roots::declare(&args.roots)?.with_scratch(&std::env::temp_dir()));
    let config = Config::load(&Sources {
        env: environment(),
        file: None,
    })?;
    let server = wired(&config, &roots)?;
    match listening {
        Some((addr, gate)) => Ok(http::serve(server, addr, gate, &roots).await?),
        None => stdio_served(server, &roots).await,
    }
}

/// La sous-commande d'`extension` que `rest` demande, menée sur le
/// dossier des extensions des données de Svarog ; ce qu'elle dit va sur
/// stdout, qui ne porte ici aucun transport.
fn extension(rest: &[std::ffi::OsString]) -> Result<(), Error> {
    if rest.first().is_some_and(|first| first == "new") {
        return scaffold(rest);
    }
    let manage = kit::manage::Manage::parse(rest)?;
    let data = data_dir()?;
    let root = data.join("extensions");
    // L'index du catalogue (SV-529), sauf si `SVAROG_PACKAGES_INDEX` en nomme un autre.
    let index = std::env::var("SVAROG_PACKAGES_INDEX")
        .unwrap_or_else(|_| svarog_review::DEFAULT_PACKAGE_INDEX.to_owned());
    let shelf = kit::manage::Shelf {
        installer: svarog_review::Installer::new(
            root.clone(),
            Arc::new(svarog_review::Git::system()),
        )
        .with_packages(svarog_review::Packages::new(index)),
        root,
        trust: data.join(svarog_review::TRUST),
    };
    let (stdout, stdin) = (std::io::stdout(), std::io::stdin());
    Ok(manage.run(&shelf, &mut stdout.lock(), &mut stdin.lock())?)
}

/// Le répertoire de données de Svarog, tel que la configuration le résout.
fn data_dir() -> Result<PathBuf, Error> {
    let config = Config::load(&Sources {
        env: environment(),
        file: None,
    })?;
    Ok(Paths::resolve(&config.paths)?.data)
}

/// Le squelette que `rest` demande, dans le dossier des extensions des
/// données de Svarog sans `--dir` ; son dossier dit sur stdout, qui ne
/// porte ici aucun transport.
#[expect(
    clippy::print_stdout,
    reason = "la sortie d'une commande d'opérateur, hors de tout transport MCP"
)]
fn scaffold(rest: &[std::ffi::OsString]) -> Result<(), Error> {
    let new = kit::New::parse(rest)?;
    let parent = match &new.dir {
        Some(dir) => dir.clone(),
        None => data_dir()?.join("extensions"),
    };
    let root = new.create(&parent)?;
    println!("Extension créée : {}", root.display());
    println!("Active-la dans Réglages › Extensions, puis lis son README.md.");
    Ok(())
}

/// Le serveur sur stdin et stdout, jusqu'à ce que le client ferme stdin.
async fn stdio_served(server: SvarogServer, roots: &Roots) -> Result<(), Error> {
    // Les racines *après* résolution : celle que l'opérateur croit avoir
    // écrite peut être un lien, et c'est ici — sur stderr, jamais sur
    // stdout, qui est le transport — qu'il le verra.
    tracing::info!(
        transport = "stdio",
        roots = ?roots.declared(),
        scratch = ?roots.scratch(),
        "serveur MCP démarré"
    );
    let running = server.serve(stdio()).await.map_err(Box::new)?;
    let reason = running.waiting().await?;
    tracing::info!(?reason, "serveur MCP arrêté");
    Ok(())
}

/// Le journal posé, puis le serveur câblé sur ses services.
///
/// Câblage des services : l'index des médias (SV-142), le rendu (SV-152)
/// et la parole (SV-148) s'injectent ici dans `SvarogServer::new` — la
/// synthèse par sa fabrique, `synthesizer::engine`. Rien n'est lancé tant
/// qu'aucun outil ne les appelle : un moteur construit au démarrage
/// refuserait de servir stdio à qui n'a posé aucune clé —
/// `SVAROG_TTS=piper`, le défaut, compris —, et la sonde du poste que la
/// file de rendu demande tiendrait à elle seule tout le budget de démarrage
/// (`render.rs`).
fn wired(config: &Config, roots: &Arc<Roots>) -> Result<SvarogServer, Error> {
    // Le journal d'abord, pour qu'un échec de résolution des répertoires y
    // suive son format.
    log::init(config.log.clone())?;
    let paths = Paths::resolve(&config.paths)?;
    // Le moteur de rendu retient la configuration entière ; il ne fait que
    // la retenir, et ne peut pas échouer (`render.rs`). La sonde du poste
    // se garde dans le cache (`poste.rs`).
    // Les effets des extensions actives se lisent une fois, au démarrage :
    // des données, jamais un processus lancé (`effects.rs`, ADR 0019).
    let effects = effects::book(&paths.data);
    let poste = Poste::new(Some(paths.cache.join("poste")));
    let renders = render::engine(config, poste, effects.clone());
    let speech = transcriber::transcribing(synthesizer::engine(config, &paths), config, &paths);
    // Les mêmes racines des deux côtés : celles que les outils consultent,
    // et celles qui bornent les chemins de médias qu'un fichier de projet
    // nomme (SV-164). Deux jeux divergeraient.
    let bounds = Arc::clone(roots) as Arc<dyn PathGuard>;
    let project = project::service(&paths, config.paths.ffmpeg.as_deref(), bounds)?;
    let server = SvarogServer::new(project, renders, speech, Arc::clone(roots))?;
    let generator = Arc::new(generator::Wired::new(&paths));
    let server = server
        .with_sfx(
            SfxLibrary::new(sfx_dir(&paths))
                .with_ffmpeg(project::binary(config.paths.ffmpeg.as_deref(), "ffmpeg")),
        )
        .with_generator(generator)
        .with_generators(Arc::new(generators::Extensions::new(&paths)))
        .with_effects(effects);
    Ok(server.with_forecasts(forecasts_file(&paths)))
}

/// Le fichier de prévision que Diffusion écrit dans le dossier de
/// l'analyse du cache (SV-463, `crates/review/src/insight/forecasts.rs`) :
/// la fenêtre et le serveur résolvent les mêmes répertoires.
fn forecasts_file(paths: &Paths) -> PathBuf {
    paths.cache.join("analyse").join("prevision.json")
}

/// Le dossier de la bibliothèque de bruitages (SV-476), celui que la
/// fenêtre montre déjà sous « Bruitages » : un son déposé là se pose par
/// son nom. Rien n'y est écrit avant le premier `add_sfx`.
fn sfx_dir(paths: &Paths) -> PathBuf {
    paths.data.join("bibliotheque").join("Bruitages")
}

// `std::env::vars()` panique sur une valeur qui n'est pas de l'Unicode ; la
// conversion avec perte garde la variable lisible, et un chemin abîmé échoue à
// l'ouverture plutôt que de disparaître.
fn environment() -> std::collections::BTreeMap<String, String> {
    std::env::vars_os()
        .map(|(name, value)| {
            (
                name.to_string_lossy().into_owned(),
                value.to_string_lossy().into_owned(),
            )
        })
        .collect()
}
