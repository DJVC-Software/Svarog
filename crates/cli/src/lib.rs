//! Adaptateur entrant : commandes clap -> cas d'usage
//!
//! Voir `docs/INGENIERIE.md` § 2.1. Le binaire `cmd/svarog` lit ses
//! arguments par [`parse`] — l'aide, la version et un refus s'arrêtent là,
//! le code décidé ([`Invocation::Done`]) —, pose le journal que
//! [`Cli::logging`] lui rend, puis appelle [`run`] avec la configuration
//! chargée. Ce qui échoue est une [`Error`] dont [`Error::exit`] est le code
//! [`Exit`] documenté : 0 succès, 1 usage, 2 entrée, 3 exécution, 4
//! interrompu ; [`report`] l'écrit sur stderr, texte ou JSON selon le
//! [`Format`] que `--json` choisit, et ne l'ajoute au journal que si
//! celui-ci est un fichier ([`Journal`]) : sur stderr, la ligne de rapport
//! est l'entrée.
//!
//! `probe` (`probe.rs`) sonde chaque fichier par le `ffprobe` que `media`
//! trouve à la demande (`ffmpeg.rs`) et écrit sa description sur stdout —
//! un tableau, ou une ligne `{"path":…,"info":…}` sous `--json` — ; un
//! fichier qui ne se sonde pas est rapporté sans arrêter les suivants, et
//! la commande rend le pire code. Les autres sous-commandes du jalon M8
//! sont déclarées dans [`Command`] pour que `svarog --help` les liste ;
//! chacune répond « pas encore disponible » (code 1) jusqu'à ce que son
//! ticket remplace la variante nue par ses arguments, son cas d'usage et sa
//! sortie sur stdout — texte pour l'humain, un objet JSON par ligne sous
//! `--json`.
//!
//! `render` (`render.rs`) relit un projet, met sa timeline dans la file de
//! rendu (SV-080) sur le ffmpeg du poste et attend son issue : le fichier
//! écrit sur stdout, la progression sur stderr — une barre si c'est un
//! terminal, une ligne JSON par bloc sinon —, et Ctrl-C qui demande
//! l'arrêt, attend que la sortie partielle ait été effacée, et rend le
//! code 4.

mod args;
mod error;
mod exit;
mod ffmpeg;
mod probe;
mod render;
mod report;
mod run;

pub use args::{Cli, Command, Invocation, LogLevel, Preset, RenderArgs, parse};
pub use error::Error;
pub use exit::Exit;
pub use report::{Format, Journal, report};
pub use run::run;
