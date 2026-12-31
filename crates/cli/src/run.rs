//! Exécution : la sous-commande vers son cas d'usage, l'issue vers la sortie.

use std::process::ExitCode;

use svarog_platform::config::Config;

use crate::args::{Cli, Command};
use crate::error::Error;
use crate::exit::Exit;
use crate::probe;
use crate::render;
use crate::report::report;

/// Exécute la commande et rend son code de sortie ; ce qui échoue est écrit
/// sur stderr dans la forme que `--json` choisit. `config` est ce que le
/// binaire a chargé : c'est là que `probe` lit `SVAROG_FFMPEG_DIR`.
#[must_use]
pub fn run(cli: &Cli, config: &Config) -> ExitCode {
    tracing::debug!(command = ?cli.command, "commande reçue");
    match dispatch(cli, config) {
        Ok(exit) => exit.into(),
        Err(error) => report(cli.format(), cli.journal(), &error),
    }
}

// Chaque ticket de M8 remplace ici sa variante nue par ses arguments, son
// appel de service et sa sortie sur stdout. Ce qui reste : le nom tel que
// tapé — le kebab-case de la variante, comme clap — et le ticket qui livre.
fn dispatch(cli: &Cli, config: &Config) -> Result<Exit, Error> {
    let (name, ticket) = match &cli.command {
        Command::Probe { files } => {
            return probe::run(files, config, cli.format(), cli.journal());
        }
        Command::Render(args) => {
            return render::run(args, config, cli.format());
        }
        Command::Transcribe => ("transcribe", "SV-171"),
        Command::Project => ("project", "SV-173"),
        Command::Schema => ("schema", "SV-173"),
        Command::Localize => ("localize", "SV-174"),
        Command::Batch => ("batch", "SV-175"),
        Command::Completions => ("completions", "SV-176"),
    };
    Err(Error::NotYetAvailable { name, ticket })
}
