//! Le `svarog-mcp` que la fenêtre lance, et où il écrit hors du projet.
//!
//! Tout ce que l'enfant écrit pour lui-même va dans un répertoire à la
//! fenêtre : son journal, et son cache des médias. Le cache surtout. Sans
//! `SVAROG_CACHE_DIR`, l'enfant prendrait le cache par défaut, qui est
//! celui du serveur de Claude : même programme, même environnement. Or
//! `DiskCache::new` (`crates/media/src/cache.rs`), au démarrage, efface
//! tous les provisoires `*.tmp.*` du cache — y compris la production que
//! Claude a en cours —, réécrit l'index par un provisoire et un renommage
//! que le serveur de Claude refait à chaque accès au cache, et vide toutes
//! les entrées s'il ne lit pas cet index, ce qui arrive à un enfant d'une
//! autre version. Lancer la fenêtre ferait échouer un appel de Claude, ou
//! lui ferait tout reproduire.
//!
//! **Ce répertoire survit à la fenêtre** (`workspace.rs`, SV-417). Il était
//! dans le répertoire temporaire, nommé du pid et retiré à la fermeture :
//! chaque réouverture refaisait les formes d'onde, les vignettes, les
//! proxys et la sonde du poste que rien n'avait changés. Il est désormais
//! une place du cache de Svarog, `fenetre/<n>`, qu'un verrou exclusif
//! réserve : deux fenêtres ouvertes ensemble ont deux places, donc deux
//! caches, et la suivante reprend une place libérée avec ce qu'elle
//! garde. Le cache y reste borné par son plafond (`DiskCache`) ; le
//! journal de l'enfant y est réécrit à chaque lancement.

use std::env::consts::EXE_SUFFIX;
use std::ffi::OsString;
use std::fs::{self, File};
use std::io;
use std::path::{Path, PathBuf};
use std::process::Command;

use svarog_review::{ChildServer, ProjectPath, ServedServer};

/// La variable par laquelle `svarog-mcp` prend son cache
/// (`crates/platform/src/config.rs`).
const CACHE_DIR: &str = "SVAROG_CACHE_DIR";

/// Le serveur, tel que le `PATH` le trouve et que `just app` le pose.
const SERVER: &str = "svarog-mcp";

/// Le `svarog-mcp` que la fenêtre lance (SV-355) : celui que la ligne
/// nomme ; sinon celui posé à côté de `window`, l'exécutable de la
/// fenêtre, comme `just app` les pose, sans aucune variable ; sinon celui
/// du `PATH`, comme `.mcp.json` le nomme pour Claude Code. Une fenêtre qui
/// ne sait pas où elle est prend celui du `PATH`.
pub fn program(written: Option<PathBuf>, window: io::Result<PathBuf>) -> PathBuf {
    written
        .or_else(|| beside(&window.ok()?))
        .unwrap_or_else(|| PathBuf::from(SERVER))
}

/// Le serveur posé dans le dossier de `window`, s'il y est.
fn beside(window: &Path) -> Option<PathBuf> {
    let server = window.with_file_name(format!("{SERVER}{EXE_SUFFIX}"));
    server.is_file().then_some(server)
}

/// Un fichier ou un répertoire de la fenêtre ne se crée pas.
#[derive(Debug, thiserror::Error)]
#[error("créer {} : {source}", path.display())]
pub struct Unwritable {
    /// Ce qui ne se crée pas.
    pub path: PathBuf,
    /// Détail du système.
    pub source: io::Error,
}

/// `program`, borné à `roots`, qui journalise et garde son cache sous
/// `dir`, créé s'il manque, et à qui la fenêtre fera lire `project`.
///
/// # Errors
///
/// [`Unwritable`] si `dir` ou le journal ne se crée pas.
pub fn server(
    program: &Path,
    roots: &[OsString],
    dir: &Path,
    project: ProjectPath,
) -> Result<ChildServer, Unwritable> {
    let (command, journal) = command(program, roots, dir)?;
    Ok(ChildServer {
        command,
        journal,
        project,
        held: true,
        patience: crate::PATIENCE,
    })
}

/// Le même serveur que [`server`], que la fenêtre lancera en HTTP pour
/// ses extensions (SV-407).
///
/// # Errors
///
/// [`Unwritable`] si `dir` ou le journal ne se crée pas.
pub fn served(
    program: &Path,
    roots: &[OsString],
    dir: &Path,
    project: ProjectPath,
) -> Result<ServedServer, Unwritable> {
    let (command, journal) = command(program, roots, dir)?;
    Ok(ServedServer {
        command,
        journal,
        project,
        patience: crate::PATIENCE,
    })
}

/// `program` et ses racines, son cache sous `dir`, et son journal ouvert
/// dans `dir`, créé s'il manque.
fn command(program: &Path, roots: &[OsString], dir: &Path) -> Result<(Command, File), Unwritable> {
    fs::create_dir_all(dir).map_err(|source| Unwritable {
        path: dir.to_path_buf(),
        source,
    })?;
    let mut command = Command::new(program);
    for root in roots {
        command.arg("--root").arg(root);
    }
    command.env(CACHE_DIR, dir.join("cache"));
    let path = dir.join("svarog-mcp.log");
    let journal = File::create(&path).map_err(|source| Unwritable { path, source })?;
    Ok((command, journal))
}

#[cfg(test)]
mod tests {
    use std::env;
    use std::error::Error as StdError;

    use super::*;
    use crate::workspace::Workspace;

    type TestResult = Result<(), Box<dyn StdError>>;

    fn project() -> Result<ProjectPath, Box<dyn StdError>> {
        Ok(ProjectPath::new(env::temp_dir().join("test.svarog"))?)
    }

    fn dir(name: &str) -> PathBuf {
        env::temp_dir().join(format!(
            "svarog-review-server-{name}-{}",
            std::process::id()
        ))
    }

    /// Le répertoire `name`, neuf et vide.
    fn empty(name: &str) -> Result<PathBuf, Box<dyn StdError>> {
        let dir = dir(name);
        // Absent au premier passage : rien à retirer n'est pas un échec.
        let _ = fs::remove_dir_all(&dir);
        fs::create_dir_all(&dir)?;
        Ok(dir)
    }

    /// L'exécutable `name` de ce poste, dans `dir`.
    fn exe(dir: &Path, name: &str) -> PathBuf {
        dir.join(format!("{name}{EXE_SUFFIX}"))
    }

    /// LE CRITÈRE de SV-355 : lancée sans argument, la fenêtre trouve le
    /// serveur posé à côté d'elle, sans aucune variable d'environnement.
    ///
    /// La mutation qu'il tue : le serveur d'à côté jamais regardé, celui du
    /// `PATH` lancé à sa place.
    #[test]
    fn the_server_beside_the_window_is_taken_without_any_variable() -> TestResult {
        let dir = empty("a-cote")?;
        fs::write(exe(&dir, "svarog-mcp"), "")?;
        let taken = program(None, Ok(exe(&dir, "svarog-review")));
        fs::remove_dir_all(&dir)?;
        assert_eq!(taken, exe(&dir, "svarog-mcp"));
        Ok(())
    }

    /// La mutation qu'il tue : le serveur d'à côté nommé sans qu'il y soit,
    /// et la fenêtre qui ne trouve rien à lancer.
    #[test]
    fn without_a_server_beside_it_the_window_takes_the_one_of_the_path() -> TestResult {
        let dir = empty("sans-serveur")?;
        let taken = program(None, Ok(exe(&dir, "svarog-review")));
        let lost = program(None, Err(io::Error::other("exécutable introuvable")));
        fs::remove_dir_all(&dir)?;
        assert_eq!(taken, PathBuf::from("svarog-mcp"));
        assert_eq!(lost, PathBuf::from("svarog-mcp"));
        Ok(())
    }

    /// La mutation qu'il tue : le serveur d'à côté préféré à celui que la
    /// ligne nomme.
    #[test]
    fn a_server_named_on_the_line_wins_over_the_one_beside() -> TestResult {
        let dir = empty("nomme")?;
        fs::write(exe(&dir, "svarog-mcp"), "")?;
        let written = PathBuf::from("/bin/mcp");
        let taken = program(Some(written.clone()), Ok(exe(&dir, "svarog-review")));
        fs::remove_dir_all(&dir)?;
        assert_eq!(taken, written);
        Ok(())
    }

    /// La mutation qu'il tue : un enfant lancé sans `SVAROG_CACHE_DIR`, ou
    /// avec un cache hors du répertoire de la fenêtre — celui de Claude.
    #[test]
    fn the_child_keeps_its_cache_under_the_window_directory() -> TestResult {
        let dir = dir("cache");
        let child = server(Path::new("svarog-mcp"), &[], &dir, project()?)?;
        let cache = child
            .command
            .get_envs()
            .find(|(name, _)| *name == "SVAROG_CACHE_DIR")
            .and_then(|(_, value)| value)
            .map(PathBuf::from)
            .ok_or("SVAROG_CACHE_DIR absent")?;
        // Le journal ouvert, Windows refuserait d'effacer le répertoire.
        drop(child);
        fs::remove_dir_all(&dir)?;
        assert!(cache.starts_with(&dir), "{}", cache.display());
        Ok(())
    }

    /// LE CRITÈRE de SV-417 : deux fenêtres ouvertes ensemble ont deux
    /// places ; la place d'une fenêtre fermée garde son cache, et la
    /// fenêtre suivante la reprend.
    ///
    /// Les mutations qu'il tue : la place retirée à la fermeture, qui
    /// refaisait tout à la réouverture ; une seule place pour deux
    /// fenêtres, dont les serveurs se videraient leur cache.
    #[test]
    fn a_closed_window_leaves_its_cache_to_the_next_and_two_windows_never_share() -> TestResult {
        let cache = empty("places")?;
        let first = Workspace::claim(&cache)?;
        let second = Workspace::claim(&cache)?;
        assert_ne!(first.path(), second.path());
        let child = server(Path::new("svarog-mcp"), &[], first.path(), project()?)?;
        fs::create_dir(first.path().join("cache"))?;
        fs::write(first.path().join("cache").join("index"), "{}")?;
        let kept = first.path().to_path_buf();
        drop(child);
        drop(first);
        let next = Workspace::claim(&cache)?;
        let index = fs::read_to_string(next.path().join("cache").join("index"))?;
        drop((next, second));
        fs::remove_dir_all(&cache)?;
        assert_eq!(index, "{}");
        assert!(kept.ends_with("fenetre/0"), "{}", kept.display());
        Ok(())
    }

    /// Chaque racine part au serveur, dans l'ordre, et le journal est
    /// sous le répertoire de la fenêtre, jamais à côté du projet.
    #[test]
    fn every_root_reaches_the_child_and_its_journal_is_in_the_window_directory() -> TestResult {
        let dir = dir("racines");
        let roots = [OsString::from("/un"), OsString::from("/deux")];
        let child = server(Path::new("svarog-mcp"), &roots, &dir, project()?)?;
        let args: Vec<_> = child.command.get_args().collect();
        assert_eq!(args, ["--root", "/un", "--root", "/deux"]);
        let journals: Vec<_> = fs::read_dir(&dir)?.collect::<Result<_, _>>()?;
        assert_eq!(journals.len(), 1, "{journals:?}");
        drop(child);
        fs::remove_dir_all(&dir)?;
        Ok(())
    }
}
