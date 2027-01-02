//! Les extensions (SV-407, ADR 0019) : des programmes que l'utilisateur
//! installe dans `extensions/<nom>/` des données de Svarog, qui parlent MCP
//! sur leurs entrée et sortie standard, et qui montent par le serveur de
//! Svarog comme un agent.
//!
//! - `manifest.rs` juge `extension.toml` ; `catalog.rs` trouve les
//!   dossiers et prend l'empreinte de chaque manifeste.
//! - `trust.rs` retient ce que Réglages a activé, sous cette empreinte.
//! - `start.rs` lance une extension, sans shell, depuis son dossier ;
//!   `runner.rs` et `call.rs` la mènent, aux bornes de l'ADR, et
//!   `bounded.rs` refuse un message de plus de 1 Mio ; `declared.rs`
//!   relève l'ordre où elle déclare les paramètres de ses outils.
//! - `install.rs` installe, met à jour et retire une extension depuis un
//!   dossier, une archive, un dépôt Git ou un exemple livré (SV-511).
//! - `settings.rs` est la section de Réglages qui les liste et les active.
//! - `bench.rs` est ce que la fenêtre tient des extensions de son projet :
//!   leurs tableaux (`board.rs`), et de quoi leur demander un appel, avec
//!   l'objet `svarog` de `session.rs`.
//!
//! - `pane.rs` juge l'onglet ou la carte qu'une extension déclare, et
//!   `blocks.rs` les blocs dont elle les remplit (SV-498).
//! - `outlet.rs` branche à Diffusion le connecteur de publication
//!   qu'une extension fournit (SV-498), son processus à la fenêtre.
//!
//! **Seule la fenêtre lance une extension, et seulement sur un geste de
//! l'utilisateur** : l'activation dans Réglages, puis l'ouverture d'un
//! projet. Le serveur MCP n'en lance jamais, et aucun outil n'en
//! déclenche une (docs/INGENIERIE.md § 7).

mod bench;
mod blocks;
mod board;
mod bounded;
mod call;
mod catalog;
mod declared;
mod generator;
mod install;
mod manifest;
mod offers;
pub(crate) mod outlet;
mod packages;
mod pane;
mod runner;
mod session;
mod settings;
mod socket;
mod start;
#[cfg(test)]
pub(crate) mod tests;
mod trust;

// Le lancement sans shell, la borne d'un message et la poignée de main,
// que le fournisseur « serveur MCP » (SV-471) reprend tels quels.
pub(crate) use bounded::Bounded;
pub(crate) use runner::{BOUNDS, Quiet, handshake};
pub(crate) use start::{Pipe, Process, Start};

pub use bench::Bench;
pub use blocks::{Action, Block, Chart, Frame, RENDER, Shape, Tone};
pub use board::{Drawn, Outcome, Standing, Status, ToolSpec};
pub use catalog::{Found, MANIFEST, scan};
pub use generator::{Demand, Host, HostError, Offered, RunError, generate};
#[cfg(test)]
pub(crate) use install::Limits;
pub use install::{Fetch, Git, InstallError, Installed, Installer, Origin, Source};
pub use manifest::{Manifest, ManifestError};
pub use offers::{Maker, Offer, Offers, Passage};
pub use outlet::Outlets;
#[cfg(any(test, feature = "fixtures"))]
pub use packages::Served;
pub use packages::{
    Category, DEFAULT_INDEX, Index, PackError, Package, PackageError, Packages, Packed, SVAROG,
    pack,
};
pub use pane::{Pane, Place};
pub(crate) use session::KEY;
pub use session::{Here, Request, Session};
pub use settings::Catalog;
#[cfg(test)]
pub(crate) use settings::RELOAD;
pub use socket::{CAPABILITIES, Socket};
pub use trust::{TRUST, Trust};
