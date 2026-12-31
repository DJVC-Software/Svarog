//! Lancement d'un processus : tableau d'arguments, délai, capture bornée,
//! ligne de commande journalisée. Aucun shell (`docs/INGENIERIE.md` § 7).
//!
//! Deux lancements, deux réponses au Ctrl-C du terminal : un processus
//! court ([`Command::run`]) le reçoit avec son appelant, un processus suivi
//! ([`Command::start`]) a son propre groupe et ne s'arrête que sur demande.
//! Un processus court peut recevoir une entrée
//! ([`Command::run_with_input`]) : ce qu'on lui écrit, puis la fin du flux.
//! Ce que ses trois flux deviennent pendant qu'il tourne : `streams.rs`.

use std::ffi::{OsStr, OsString};
use std::fmt;
use std::io;
use std::path::PathBuf;
use std::process::{ExitStatus, Stdio};
use std::time::Duration;

use tokio::process::Child;

use self::streams::collect;

mod streams;

/// 1 Mio par flux : au-delà de tout JSON de `ffprobe`, et bien en deçà de ce
/// qu'un rendu écrit sur stderr — ce cas-là se suit en continu, il ne se
/// capture pas.
pub const DEFAULT_CAPTURE_LIMIT: usize = 1024 * 1024;

/// Un processus à lancer. Les arguments arrivent tels quels au programme :
/// aucune interpolation, aucun shell.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Command {
    /// Exécutable : nom nu résolu par le `PATH`, ou chemin.
    pub program: PathBuf,
    /// Arguments, un par élément.
    pub args: Vec<OsString>,
    /// Au-delà, le processus est tué et [`Command::run`] échoue.
    pub timeout: Duration,
    /// Octets conservés par flux ; le reste est lu puis jeté.
    pub capture_limit: usize,
}

/// Ce qu'un processus terminé a laissé.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Output {
    /// Code de sortie ou signal. Un code non nul n'est pas une erreur ici :
    /// seul l'appelant sait ce que son programme veut dire par là.
    pub status: ExitStatus,
    /// Premiers octets de stdout, jusqu'à `capture_limit`.
    pub stdout: Vec<u8>,
    /// Premiers octets de stderr, jusqu'à `capture_limit`.
    pub stderr: Vec<u8>,
}

/// Échec de lancement ou de suivi. Chaque variante porte la ligne de commande.
#[derive(Debug, thiserror::Error)]
pub enum Error {
    /// Le programme n'a pas démarré (introuvable, non exécutable…).
    #[error("lancer « {command} » : {source}")]
    Spawn {
        /// Ligne de commande.
        command: String,
        /// Détail du système.
        source: io::Error,
    },
    /// Une lecture de flux ou l'attente de fin a échoué.
    #[error("suivre « {command} » : {source}")]
    Capture {
        /// Ligne de commande.
        command: String,
        /// Détail du système.
        source: io::Error,
    },
    /// Le délai est dépassé ; le processus a été tué.
    #[error("« {command} » (pid {pid}) tué après {timeout:?}")]
    Timeout {
        /// Ligne de commande.
        command: String,
        /// Délai accordé.
        timeout: Duration,
        /// Identifiant du processus tué, pour recouper avec le système.
        pid: u32,
    },
}

impl Command {
    /// Programme, arguments et délai ; capture bornée à [`DEFAULT_CAPTURE_LIMIT`].
    #[must_use]
    pub fn new(
        program: impl Into<PathBuf>,
        args: impl IntoIterator<Item = impl Into<OsString>>,
        timeout: Duration,
    ) -> Self {
        Self {
            program: program.into(),
            args: args.into_iter().map(Into::into).collect(),
            timeout,
            capture_limit: DEFAULT_CAPTURE_LIMIT,
        }
    }

    /// Lance, attend la fin dans le délai, rend les flux capturés.
    ///
    /// # Errors
    ///
    /// [`Error::Spawn`] si le programme ne démarre pas, [`Error::Timeout`] s'il
    /// dépasse le délai (il est alors tué), [`Error::Capture`] sur une erreur
    /// d'entrée-sortie pendant le suivi.
    pub async fn run(&self) -> Result<Output, Error> {
        self.run_fed(None).await
    }

    /// Lance comme [`Command::run`], écrit `input` sur l'entrée standard de
    /// l'enfant, puis la ferme.
    ///
    /// Une trame passe ainsi d'un processus à l'autre sans fichier
    /// provisoire (SV-149). Le même délai couvre l'écriture, la lecture et
    /// l'attente.
    ///
    /// # Errors
    ///
    /// Celles de [`Command::run`] ; [`Error::Capture`] aussi si l'écriture
    /// échoue autrement que sur un enfant sorti sans tout lire.
    pub async fn run_with_input(&self, input: &[u8]) -> Result<Output, Error> {
        self.run_fed(Some(input)).await
    }

    async fn run_fed(&self, input: Option<&[u8]>) -> Result<Output, Error> {
        let line = self.to_string();
        tracing::debug!(command = %line, timeout = ?self.timeout, "lancement");
        let stdin = if input.is_some() {
            Stdio::piped()
        } else {
            Stdio::null()
        };
        let mut child = self
            .spawn(Group::Shared, stdin)
            .map_err(|source| Error::Spawn {
                command: line.clone(),
                source,
            })?;
        // `id()` n'est `None` qu'une fois l'enfant attendu jusqu'au bout ;
        // personne ne l'a encore attendu.
        let pid = child
            .id()
            .unwrap_or_else(|| unreachable!("enfant tout juste lancé"));
        let followed = collect(&mut child, self.capture_limit, &line, input);
        match tokio::time::timeout(self.timeout, followed).await {
            Ok(Ok(output)) => {
                tracing::debug!(command = %line, status = %output.status, "terminé");
                Ok(output)
            }
            Ok(Err(source)) => Err(Error::Capture {
                command: line,
                source,
            }),
            Err(_elapsed) => {
                kill(&mut child, &line).await;
                Err(Error::Timeout {
                    command: line,
                    timeout: self.timeout,
                    pid,
                })
            }
        }
    }

    /// Lance et rend l'enfant, ses flux ouverts : à l'appelant de les lire,
    /// d'attendre la fin et d'arrêter.
    ///
    /// Ni [`Command::timeout`] ni [`Command::capture_limit`] ne s'appliquent :
    /// ils décrivent ce que [`Command::run`] fait d'un processus court, quand
    /// celui-ci se suit en continu et s'arrête sur demande — un rendu ffmpeg
    /// (SV-079), qui dure ce qu'il dure, écrit sa progression au fil de l'eau
    /// et s'annule.
    ///
    /// À appeler dans un contexte tokio — depuis une tâche, ou sous un
    /// [`Handle::enter`](tokio::runtime::Handle::enter) : l'enfant s'y
    /// enregistre pour être récolté.
    ///
    /// **L'enfant a son propre groupe de processus** : le
    /// Ctrl-C du terminal ne l'atteint plus. Un processus suivi ne s'arrête
    /// que par la demande de son appelant, qui est seul à savoir ce qu'il
    /// faut effacer derrière — sans cela, le signal tuerait ffmpeg avant
    /// que l'annulation ne soit lue, et l'appelant lirait un échec
    /// d'encodage là où il attendait un arrêt.
    ///
    /// # Errors
    ///
    /// [`Error::Spawn`] si le programme ne démarre pas.
    pub fn start(&self) -> Result<Child, Error> {
        let line = self.to_string();
        tracing::debug!(command = %line, "lancement suivi");
        self.spawn(Group::Own, Stdio::null())
            .map_err(|source| Error::Spawn {
                command: line,
                source,
            })
    }

    fn spawn(&self, group: Group, stdin: Stdio) -> io::Result<Child> {
        let mut command = tokio::process::Command::new(&self.program);
        command
            .args(&self.args)
            // Jamais hérité : un enfant qui hériterait de stdin lirait le
            // protocole MCP. Il reçoit ce qu'on lui écrit, ou rien.
            .stdin(stdin)
            .stdout(Stdio::piped())
            .stderr(Stdio::piped())
            // Si le futur est abandonné, le processus ne survit pas.
            .kill_on_drop(true);
        if group == Group::Own {
            detach(&mut command);
        }
        command.spawn()
    }
}

/// Qui reçoit le Ctrl-C de la console où le processus est lancé.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Group {
    /// L'enfant reste dans le groupe de l'appelant : le signal du terminal
    /// les atteint tous les deux. C'est ce que veut un processus court
    /// ([`Command::run`]), qu'un Ctrl-C doit emporter avec son appelant.
    Shared,
    /// L'enfant a son groupe : le signal du terminal ne l'atteint pas, et
    /// son appelant décide seul de son arrêt.
    Own,
}

/// Sort `command` du groupe de processus de l'appelant.
///
/// Sous Unix, le terminal envoie `SIGINT` au groupe de premier plan
/// entier ; sous Windows, la console diffuse `CTRL_C_EVENT` à tous les
/// processus qui lui sont attachés. Un groupe à soi ferme les deux voies.
#[cfg(unix)]
fn detach(command: &mut tokio::process::Command) {
    // 0 : l'enfant fonde un groupe dont il est le chef.
    command.process_group(0);
}

/// Voir la version Unix ; `CREATE_NEW_PROCESS_GROUP` vaut `0x0000_0200`
/// (`processthreadsapi.h`). Aucune console n'est créée : le drapeau ne
/// change que la diffusion du signal, et std y ajoute toujours
/// `CREATE_UNICODE_ENVIRONMENT`.
#[cfg(windows)]
fn detach(command: &mut tokio::process::Command) {
    command.creation_flags(0x0000_0200);
}

// Ligne rejouable dans un terminal : un argument vide ou avec un blanc est
// entre guillemets.
impl fmt::Display for Command {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(&quote(self.program.as_os_str()))?;
        for arg in &self.args {
            write!(f, " {}", quote(arg))?;
        }
        Ok(())
    }
}

fn quote(word: &OsStr) -> String {
    let text = word.to_string_lossy();
    if text.is_empty() || text.contains(char::is_whitespace) {
        format!("\"{text}\"")
    } else {
        text.into_owned()
    }
}

async fn kill(child: &mut Child, line: &str) {
    if let Err(error) = child.kill().await {
        tracing::warn!(command = %line, %error, "processus non tué après le délai");
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_command_line_quotes_arguments_with_blanks() {
        let command = Command::new("ffmpeg", ["-i", "my clip.mp4", ""], Duration::from_secs(1));
        assert_eq!(command.to_string(), "ffmpeg -i \"my clip.mp4\" \"\"");
    }
}
