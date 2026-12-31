//! Technique partagé : configuration, journalisation, chemins, processus
//!
//! Rien de métier ici (`docs/INGENIERIE.md` § 2.2). Aucun état global : la
//! configuration se charge depuis des sources reçues en argument, les chemins
//! se résolvent depuis cette configuration, et le journal s'initialise une
//! fois, par le binaire. Une clé d'API voyage en [`secret::SecretString`],
//! que `Debug` masque.

pub mod config;
pub mod log;
pub mod paths;
pub mod process;
pub mod secret;
