//! L'attache en enfant : la fenêtre lance son propre `svarog-mcp` et lui
//! parle sur ses entrée et sortie standard.
//!
//! Piège : un enfant dont la sortie d'erreur est un tube que personne ne
//! lit se fige dès que le tube est plein — il se bloque en écrivant son
//! journal, et le client attend une réponse qui ne vient plus. Mesuré le
//! 2026-09-29 sous Windows 11 : ce tube gardé ouvert sans lecteur
//! (`.stderr(Stdio::piped())` et le second membre de `spawn` retenu),
//! `cargo nextest run -p svarog-mcp-server -E 'test(a_chatty_server)'`
//! tombe sur « appel 60 : timed out waiting on channel » — soixante
//! refus répondus sous `RUST_LOG=debug`, puis plus rien. Lâché aussitôt,
//! le même tube ne fige rien : l'attache ne passe pas `initialize`.
//! La sortie d'erreur de l'enfant est donc un fichier, et le type
//! [`ChildServer`] n'admet rien d'autre : ni tube, ni la sortie d'erreur de
//! la fenêtre, où le journal du serveur se mêlerait au sien.
//!
//! Second piège, à la fermeture : rmcp ne tue un enfant qui ne sort pas
//! qu'au bout de trois secondes, dans une tâche asynchrone
//! (`graceful_shutdown`, `transport/child_process.rs` de rmcp 3.3.0), et
//! l'arrêt du runtime abandonne cette tâche avant. Un serveur figé
//! survivrait à la fenêtre. L'enfant est donc lancé `kill_on_drop` : quand
//! le runtime lâche la tâche qui le tient, tokio le tue sur-le-champ.

use std::fs::File;
use std::io;
use std::path::PathBuf;
use std::process::Command;
use std::time::Duration;

use rmcp::transport::TokioChildProcess;
use tokio::runtime::Handle;

use super::{Link, Tenure, Terms, Wake, attach};
use crate::domain::ProjectPath;

/// Le serveur que la fenêtre lance.
#[derive(Debug)]
pub struct ChildServer {
    /// `svarog-mcp` et ses arguments, `--root` compris, et ce qu'il hérite
    /// de l'environnement. Ses trois flux sont posés par l'attache : ce
    /// qu'on y aurait mis est remplacé.
    pub command: Command,
    /// Où la sortie d'erreur du serveur s'écrit.
    pub journal: File,
    /// Le projet que la fenêtre fait lire et écrire par ce serveur.
    pub project: ProjectPath,
    /// Vrai si le projet reste ouvert, et son verrou pris, tant que la
    /// fenêtre est là : son historique vit alors d'un geste à l'autre.
    /// Faux, il s'ouvre et se referme à chaque échange.
    pub held: bool,
    /// Ce que la fenêtre attend la réponse d'un appel, lecture entière
    /// comprise, avant de tenir le serveur pour perdu et de l'arrêter.
    pub patience: Duration,
}

/// Le client attaché à son enfant.
#[derive(Debug)]
pub struct Spawned {
    /// Le client, que la fenêtre tient.
    pub link: Link,
    /// Le pid de l'enfant, que l'OS donne tant que le processus n'a pas
    /// été attendu : ce qui ne se peut pas avant la première réponse.
    pub pid: Option<u32>,
}

/// Le serveur n'a pas pu être lancé.
#[derive(Debug, thiserror::Error)]
#[error("lancer {} : {source}", program.display())]
pub struct SpawnError {
    /// Le programme que la commande nomme.
    pub program: PathBuf,
    /// Détail du système.
    pub source: io::Error,
}

/// Lance `server` et y attache la fenêtre, sur `runtime`.
///
/// La fenêtre n'ouvre aucun `.svarog` : elle demandera au serveur de le
/// faire, et le seul verrou posé sur le fichier sera celui de l'enfant.
///
/// # Errors
///
/// [`SpawnError`] si le processus ne démarre pas. Un processus qui démarre
/// puis meurt avant `initialize` n'est pas une erreur ici : c'est
/// [`Delivery::Lost`](crate::Delivery::Lost), première réponse du [`Link`].
pub fn attach_child(
    runtime: &Handle,
    server: ChildServer,
    wake: impl Wake,
) -> Result<Spawned, SpawnError> {
    let ChildServer {
        command,
        journal,
        project,
        held,
        patience,
    } = server;
    let program = PathBuf::from(command.get_program());
    let mut command = tokio::process::Command::from(command);
    command.kill_on_drop(true);
    // Les flux d'un processus tokio s'enregistrent auprès du runtime qui
    // les lira : le lancement se fait dans son contexte, depuis n'importe
    // quel fil.
    let _entered = runtime.enter();
    // Le second membre est le tube de la sortie d'erreur, qui n'existe que
    // pour une sortie en `piped` : ici, toujours `None`.
    let (transport, _) = TokioChildProcess::builder(command)
        .stderr(journal)
        .spawn()
        .map_err(|source| SpawnError { program, source })?;
    let pid = transport.id();
    let terms = Terms {
        tenure: if held {
            Tenure::Held(project)
        } else {
            Tenure::Own(project)
        },
        patience,
    };
    Ok(Spawned {
        link: attach(runtime, transport, wake, terms),
        pid,
    })
}
