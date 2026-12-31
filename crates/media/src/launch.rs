//! Ce que les adaptateurs par processus (`ffprobe.rs`, `ffmpeg_frames.rs`,
//! `ffmpeg_audio.rs`, `thumbnails.rs`) partagent : un appel synchrone
//! devant un `platform::process` asynchrone, la traduction de ce qui
//! empêche un lancement vers les erreurs du domaine, toujours avec le
//! chemin du média, l'écriture d'un fichier de sortie qui ne laisse rien
//! derrière elle en cas d'échec, et le journal de chaque processus. Seule
//! [`produce`] sort du crate : un adaptateur d'au-dessus qui écrit un
//! fichier par ffmpeg — l'ajustement de durée de `speech` (SV-103) — lance
//! le processus par elle plutôt que de refaire l'exécuteur, la queue de
//! stderr et l'effacement.
//!
//! Chaque processus laisse trois lignes au plus, sous `svarog_media=debug`
//! (SV-065, `traced.rs`) : au lancement, la ligne de commande complète, à
//! coller telle quelle dans un terminal (`command_line.rs`) ; à la fin, le
//! code de sortie et la durée ; en cas d'échec, les dernières lignes de
//! stderr en `warn` (`stderr.rs`), là où ffmpeg écrit la cause. Jamais le
//! contenu d'un fichier ni ce qu'un processus a rendu sur stdout : une
//! trame, un flux d'échantillons. `platform::process` écrit sa propre ligne
//! de lancement, sous sa cible : celle-ci est celle du crate, dans le span
//! de l'opération (`journal.rs`). La détection des binaires
//! (`ffmpeg_bin.rs`) lance par `traced.rs` aussi : ses trois processus
//! laissent les mêmes lignes, sans span ni erreur du domaine.
//!
//! Le port est synchrone et `platform::process` ne l'est pas. Chaque
//! lancement bloque sur un exécuteur `current_thread` créé pour lui, la
//! recette de `#[tokio::test]` : il se construit en microsecondes quand le
//! processus coûte des dizaines de millisecondes, et il meurt avec le
//! lancement. Un exécuteur gardé dans la structure devrait être abandonné
//! hors de tout contexte asynchrone, ce que l'appelant ne contrôle pas : le
//! dernier `Arc` d'un port tombe où il tombe, et tokio refuse d'y détruire
//! un exécuteur.

use std::borrow::Cow;
use std::fs;
use std::io;
use std::path::Path;
use std::process::ExitStatus;

use svarog_platform::process::{self, Command, Output};

use crate::domain::Error;

mod command_line;
mod stderr;
pub(crate) mod traced;

/// Bloque le fil appelant sur `future`, un lancement pour le média `path`.
///
/// Un exécuteur ne se démarre pas dans un exécuteur : appelé depuis une
/// tâche tokio (le serveur MCP), le lancement tourne sur un fil dédié avec
/// le sien, au lieu de faire paniquer tokio. Depuis une tâche tokio, passer
/// par `spawn_blocking` reste préférable : ce fil-ci bloque son appelant.
pub(crate) fn block_on<T: Send>(
    path: &Path,
    future: impl Future<Output = Result<T, Error>> + Send,
) -> Result<T, Error> {
    if tokio::runtime::Handle::try_current().is_ok() {
        // Le span de l'opération est entré sur le fil appelant ; le fil
        // dédié le reprend, pour que les lignes du processus le portent.
        let span = tracing::Span::current();
        return std::thread::scope(|scope| {
            match scope
                .spawn(|| span.in_scope(|| block_alone(path, future)))
                .join()
            {
                Ok(result) => result,
                Err(_) => Err(unreadable(path, io::Error::other("lancement interrompu"))),
            }
        });
    }
    block_alone(path, future)
}

fn block_alone<T>(path: &Path, future: impl Future<Output = Result<T, Error>>) -> Result<T, Error> {
    let runtime = tokio::runtime::Builder::new_current_thread()
        .enable_all()
        .build()
        .map_err(|source| unreadable(path, source))?;
    runtime.block_on(future)
}

/// Lance `command` pour le média `path` ; la sortie du processus s'il a
/// réussi. Chaque étape laisse sa ligne de journal (`traced.rs`).
///
/// Un échec de lancement est [`Error::Unreadable`] — le binaire a été
/// vérifié au démarrage par [`crate::FfmpegBinaries`], ce cas est une
/// installation qui a bougé — ou [`Error::Timeout`] ; un code de sortie non
/// nul est [`Error::Unreadable`] avec les derniers octets de stderr, où
/// ffmpeg écrit la cause.
///
/// **Le programme s'y nomme par son nom de fichier, jamais par son
/// chemin.** Le binaire vit dans un répertoire du poste — celui que
/// `SVAROG_FFMPEG_DIR` ou le `PATH` a donné à la détection —, hors des
/// racines que le serveur MCP déclare, et le message de l'erreur sort tel
/// quel dans un refus d'outil, où l'ADR 0007 interdit un chemin absolu
/// hors racines (SV-149). La ligne de commande entière reste au journal
/// (`traced.rs`).
pub(crate) async fn run(command: &Command, path: &Path) -> Result<Output, Error> {
    let output = traced::run(command)
        .await
        .map_err(|source| launch_error(command, path, source))?;
    if output.status.success() {
        return Ok(output);
    }
    let tail = stderr::tail(&output.stderr);
    let detail = if tail.is_empty() {
        exited(command, output.status)
    } else {
        tail
    };
    Err(unreadable(
        path,
        io::Error::new(io::ErrorKind::InvalidData, detail),
    ))
}

/// Ce qu'un processus sorti en échec sans rien dire sur stderr laisse au
/// message : son programme et son code.
fn exited(command: &Command, status: ExitStatus) -> String {
    format!("{} terminé avec {status}", program(command))
}

/// Le nom de fichier du programme, sans le répertoire qui le porte.
fn program(command: &Command) -> Cow<'_, str> {
    command
        .program
        .file_name()
        .unwrap_or_default()
        .to_string_lossy()
}

/// Lance `command`, qui écrit `output` pour le média `path`, et bloque le
/// fil appelant jusqu'à sa fin, au plus le délai de la commande.
///
/// Le dossier de `output` est créé s'il manque. Un échec — refus, délai
/// dépassé — efface ce que ffmpeg a commencé d'écrire, pour qu'un fichier
/// partiel ne passe pas pour un résultat au prochain appel ; derrière
/// [`crate::DiskCache`], `output` est un provisoire renommé après coup, ce
/// qui couvre aussi le moteur qui tombe pendant l'écriture.
///
/// # Errors
///
/// [`Error::Unwritable`] si le dossier ne se crée pas ; [`Error::Timeout`]
/// au-delà du délai de la commande ; [`Error::Unreadable`] si le processus
/// ne se lance pas ou termine en échec, avec ses derniers octets de
/// stderr, où ffmpeg écrit la cause.
pub fn produce(command: &Command, path: &Path, output: &Path) -> Result<(), Error> {
    if let Some(dir) = output.parent() {
        fs::create_dir_all(dir).map_err(|source| Error::Unwritable {
            path: dir.to_path_buf(),
            source,
        })?;
    }
    let result = block_on(path, async { run(command, path).await.map(|_| ()) });
    if result.is_err() {
        discard_partial(output);
    }
    result
}

// L'échec du lancement est celui qui remonte ; un fichier partiel qui
// résiste à l'effacement se signale, il ne le remplace pas.
fn discard_partial(output: &Path) {
    match fs::remove_file(output) {
        Ok(()) => {}
        Err(error) if error.kind() == io::ErrorKind::NotFound => {}
        Err(error) => {
            tracing::warn!(output = %output.display(), %error, "fichier partiel non effacé");
        }
    }
}

/// Avant le processus : le « No such file » de ffmpeg est celui de la
/// bibliothèque C, dans la langue du système ; `metadata` a un `ErrorKind`.
pub(crate) fn check_exists(path: &Path) -> Result<(), Error> {
    match fs::metadata(path) {
        Ok(_) => Ok(()),
        Err(source) if source.kind() == io::ErrorKind::NotFound => Err(Error::NotFound {
            path: path.to_path_buf(),
        }),
        Err(source) => Err(unreadable(path, source)),
    }
}

pub(crate) fn unreadable(path: &Path, source: io::Error) -> Error {
    Error::Unreadable {
        path: path.to_path_buf(),
        source,
    }
}

/// L'échec de lancement, dans les mots du domaine. Le `Display` d'un
/// [`process::Error`] porte la ligne de commande entière, chemin du
/// programme compris (voir [`run`]) : seule la cause du système en est
/// reprise, sous le nom du programme.
fn launch_error(command: &Command, path: &Path, source: process::Error) -> Error {
    match source {
        process::Error::Timeout { .. } => Error::Timeout {
            path: path.to_path_buf(),
        },
        process::Error::Spawn { source, .. } => {
            let detail = format!("lancer {} : {source}", program(command));
            unreadable(path, io::Error::new(source.kind(), detail))
        }
        process::Error::Capture { source, .. } => {
            let detail = format!("suivre {} : {source}", program(command));
            unreadable(path, io::Error::new(source.kind(), detail))
        }
    }
}

#[cfg(test)]
mod tests {
    use std::path::PathBuf;
    use std::time::Duration;

    use super::*;

    /// Un code de sortie d'échec, construit sans processus.
    #[cfg(windows)]
    fn failure() -> ExitStatus {
        std::os::windows::process::ExitStatusExt::from_raw(3)
    }

    /// Un code de sortie d'échec, construit sans processus : l'octet haut
    /// du statut brut que rend `waitpid` porte le code.
    #[cfg(unix)]
    fn failure() -> ExitStatus {
        std::os::unix::process::ExitStatusExt::from_raw(3 << 8)
    }

    /// Un échec muet sur stderr nomme le programme, jamais le répertoire
    /// du poste qui le porte.
    #[test]
    fn a_silent_failure_names_the_program_without_its_directory() {
        let program: PathBuf = ["poste-ffmpeg", "bin", "ffprobe"].iter().collect();
        let command = Command::new(program, ["-version"], Duration::ZERO);
        let detail = exited(&command, failure());
        assert_eq!(detail, format!("ffprobe terminé avec {}", failure()));
    }
}
