//! Le lancement d'une extension (ADR 0019) : son programme et ses
//! arguments tels que le manifeste les écrit, sans shell, depuis son
//! dossier.
//!
//! **Un programme écrit avec un séparateur est un chemin du dossier de
//! l'extension** (`./bin/outil`), joint à lui avant le lancement : la
//! façon dont l'OS résout un chemin relatif quand le répertoire courant de
//! l'enfant change n'est pas la même partout. Un nom nu (`python3`) se
//! cherche dans le `PATH`, comme le fait un terminal.
//!
//! **Le processus meurt avec ce qui le tient** (`kill_on_drop`) : la tâche
//! de l'extension, qui tombe quand la fenêtre ferme son projet ou quand un
//! appel est arrêté.
//!
//! **Sa sortie d'erreur va dans un fichier**, jamais dans un tube que
//! personne ne lit, qui figerait l'extension une fois plein
//! (`client/child.rs`). Le jeton du serveur de l'agent, s'il est dans
//! l'environnement de la fenêtre, n'est pas hérité : l'extension reçoit le
//! sien dans l'objet `svarog` de chaque appel.

use std::any::Any;
use std::fs::{self, File};
use std::io;
use std::path::{Path, PathBuf};
use std::process::Stdio;

use tokio::io::{AsyncRead, AsyncWrite};
use tokio::process::{ChildStdin, ChildStdout, Command};

/// La variable du jeton que `svarog-mcp` lit.
const TOKEN_VARIABLE: &str = "SVAROG_MCP_TOKEN";

/// Les deux bouts d'une extension lancée, et ce qui la tient en vie.
///
/// Des types nommés, jamais `Box<dyn AsyncRead>` : derrière un objet de
/// trait, rustc ne prouve plus que la tâche de `rmcp` est `Send`
/// (« implementation of `Send` is not general enough »).
pub(crate) struct Pipe<R, W> {
    /// Ce que l'extension écrit.
    pub read: R,
    /// Ce que l'extension lit.
    pub write: W,
    /// Lâché, le processus est tué.
    pub keep: Box<dyn Any + Send>,
}

/// Ce qui lance une extension : un processus, ou un tube en mémoire dans
/// les épreuves.
pub(crate) trait Start: Send + 'static {
    /// Ce que l'extension écrit.
    type Read: AsyncRead + Send + Sync + Unpin + 'static;
    /// Ce que l'extension lit.
    type Write: AsyncWrite + Send + Sync + Unpin + 'static;

    /// Lance l'extension, depuis le contexte d'un runtime tokio.
    ///
    /// # Errors
    ///
    /// Ce qui a empêché le lancement.
    fn start(&mut self) -> io::Result<Pipe<Self::Read, Self::Write>>;
}

/// Une extension à lancer en processus.
#[derive(Clone, Debug)]
pub(crate) struct Process {
    /// Le programme, puis ses arguments.
    pub command: Vec<String>,
    /// Le dossier de l'extension, son répertoire courant.
    pub dir: PathBuf,
    /// Le fichier où sa sortie d'erreur s'écrit.
    pub journal: PathBuf,
}

impl Start for Process {
    type Read = ChildStdout;
    type Write = ChildStdin;

    fn start(&mut self) -> io::Result<Pipe<ChildStdout, ChildStdin>> {
        let (program, args) = self
            .command
            .split_first()
            .ok_or_else(|| io::Error::other("commande vide"))?;
        let mut command = Command::new(program_in(&self.dir, program));
        command
            .args(args)
            .current_dir(&self.dir)
            .env_remove(TOKEN_VARIABLE)
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .stderr(journal(&self.journal)?)
            .kill_on_drop(true);
        let mut child = command.spawn()?;
        let read = child
            .stdout
            .take()
            .ok_or_else(|| io::Error::other("stdout"))?;
        let write = child
            .stdin
            .take()
            .ok_or_else(|| io::Error::other("stdin"))?;
        Ok(Pipe {
            read,
            write,
            keep: Box::new(child),
        })
    }
}

/// Le programme `written` : joint à `dir` s'il porte un séparateur, tel
/// quel sinon.
fn program_in(dir: &Path, written: &str) -> PathBuf {
    let path = Path::new(written);
    if path.components().count() > 1 || path.is_absolute() {
        dir.join(path)
    } else {
        path.to_path_buf()
    }
}

/// Le journal `path`, vidé, son dossier créé s'il manque.
fn journal(path: &Path) -> io::Result<File> {
    if let Some(dir) = path.parent() {
        fs::create_dir_all(dir)?;
    }
    File::create(path)
}

#[cfg(test)]
mod tests {
    use std::path::{Path, PathBuf};

    use super::program_in;

    /// La mutation qu'il tue : `./outil` laissé relatif, résolu contre le
    /// répertoire de la fenêtre sur un OS, de l'extension sur un autre.
    #[test]
    fn a_program_with_a_separator_is_taken_in_the_extension_folder() {
        let dir = Path::new("/ext/miniatures");
        assert_eq!(
            program_in(dir, "./bin/outil"),
            PathBuf::from("/ext/miniatures/./bin/outil")
        );
        assert_eq!(program_in(dir, "python3"), PathBuf::from("python3"));
    }
}
