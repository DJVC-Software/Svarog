//! Les lignes de journal d'un processus (SV-065), sous la cible du crate
//! et dans le span de l'opération s'il y en a un : au lancement, la ligne
//! de commande complète (`command_line.rs`) ; à la fin, le code de sortie
//! et la durée — la durée seule si le lancement ou le délai l'a
//! interrompu ; en `warn`, les dernières lignes de stderr (`stderr.rs`)
//! quand le code de sortie n'est pas zéro. Rien de ce que le processus a
//! rendu sur stdout : une trame, un flux d'échantillons.
//!
//! La sortie est rendue telle quelle, code de sortie compris : ce qu'un
//! échec veut dire dépend de l'appelant. Les adaptateurs le traduisent en
//! erreur du domaine avec le chemin du média (`launch.rs`) ; la détection
//! des binaires (`ffmpeg_bin.rs`) ne lit que stdout et n'a pas de média à
//! nommer.

use std::time::Instant;

use svarog_platform::process::{self, Command, Output};

use super::{command_line, stderr};
use crate::journal;

/// Lance `command` et laisse ses lignes de journal ; sa sortie telle
/// quelle, réussie ou non.
///
/// # Errors
///
/// Celles de [`Command::run`] : le processus ne démarre pas, dépasse son
/// délai, ou ses flux ne se lisent pas.
pub(crate) async fn run(command: &Command) -> Result<Output, process::Error> {
    let line = command_line::render(command);
    tracing::debug!(command = %line, "processus lancé");
    let started = Instant::now();
    let launched = command.run().await;
    let duration_ms = journal::elapsed_ms(started);
    let output = match launched {
        Ok(output) => output,
        Err(source) => {
            tracing::debug!(command = %line, duration_ms, "processus interrompu avant sa fin");
            return Err(source);
        }
    };
    tracing::debug!(command = %line, status = %output.status, duration_ms, "processus terminé");
    if !output.status.success() {
        tracing::warn!(
            command = %line,
            status = %output.status,
            stderr = %stderr::last_lines(&output.stderr),
            "processus en échec"
        );
    }
    Ok(output)
}
