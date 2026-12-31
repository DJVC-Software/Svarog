//! Les épreuves des fournisseurs, sans réseau ni clé réelle : chaque
//! service est simulé par un serveur HTTP local (`web.rs`), le trousseau
//! par un trousseau en mémoire (`keyring.rs`), un serveur MCP par le
//! bouchon du client au bout d'un tube (`mcp.rs`).

mod desk;
pub(crate) mod keyring;
mod mcp;
mod remote;
mod scrub;
mod secret;
mod settings;
mod summon;
pub(crate) mod web;

use std::error::Error as StdError;

/// Ce qu'une épreuve rend.
pub(crate) type TestResult = Result<(), Box<dyn StdError>>;

/// Le runtime des épreuves : plusieurs fils, comme celui de la fenêtre.
pub(crate) fn runtime() -> std::io::Result<tokio::runtime::Runtime> {
    tokio::runtime::Builder::new_multi_thread()
        .worker_threads(2)
        .enable_all()
        .build()
}
