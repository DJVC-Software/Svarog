//! Binaire de la CLI de Svarog — câblage des dépendances, rien d'autre.
//!
//! stdout est l'interface : résultats des commandes, un objet JSON par ligne
//! sous `--json`. Le journal va sur stderr, ou dans le fichier de
//! `--log-file`, jamais sur stdout.

use std::env;
use std::process::ExitCode;

use svarog_cli::{Error, Invocation};
use svarog_platform::config::{Config, Sources};
use svarog_platform::log;

fn main() -> ExitCode {
    let cli = match svarog_cli::parse(env::args_os()) {
        Invocation::Run(cli) => cli,
        Invocation::Done(code) => return code,
    };
    // La configuration reste entière après le journal : les commandes y
    // lisent le reste, `SVAROG_FFMPEG_DIR` pour commencer.
    let ready = Config::load(&sources())
        .map_err(Error::from)
        .and_then(|config| {
            log::init(cli.logging(config.log.clone())).map_err(Error::from)?;
            Ok(config)
        });
    match ready {
        Ok(config) => svarog_cli::run(&cli, &config),
        Err(error) => svarog_cli::report(cli.format(), cli.journal(), &error),
    }
}

// Variables seulement : aucune option ne nomme encore de fichier de
// configuration. Une variable qui n'est pas de l'UTF-8 ne peut porter aucun
// réglage `SVAROG_*` lisible ; elle est laissée de côté plutôt que d'arrêter
// le processus.
fn sources() -> Sources {
    let env = env::vars_os()
        .filter_map(|(name, value)| Some((name.into_string().ok()?, value.into_string().ok()?)))
        .collect();
    Sources { env, file: None }
}
