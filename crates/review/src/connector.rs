//! Les connecteurs de publication (SV-495) : Diffusion parle à un port,
//! [`Connector`], que Buffer implémente le premier (`buffer/connector.rs`)
//! et que d'autres services (SV-496), les réseaux ouverts (SV-497) et les
//! extensions (SV-498) implémenteront. Ajouter un service ne touche ni
//! Diffusion ni l'analyse : il se branche au [`Relay`](crate::Relay).
//!
//! - `port.rs` est le trait, `card.rs` la fiche (nom, logo, page de clé,
//!   capacités), `error.rs` ce qui l'empêche de répondre, typé.
//! - `registry.rs` tient les connecteurs branchés, `keychain.rs` leurs
//!   clés, `vault.rs` les garde au trousseau et y migre l'ancien fichier
//!   des clés Buffer.
//! - `sweep.rs` relève les chiffres et lit le bureau sur tous les
//!   connecteurs, `merge.rs` y fond les comptes vus deux fois.
//!
//! Comment en écrire un : `docs/diffusion/connecteurs.md`.

mod card;
mod error;
mod keychain;
mod merge;
mod port;
mod registry;
mod sweep;
#[cfg(test)]
pub(crate) mod tests;
mod vault;

pub(crate) use card::{Capability, Card};
pub(crate) use error::{ConnectorError, Fault};
pub(crate) use keychain::{BUFFER, Keychain};
pub(crate) use port::{Audience, Call, Connector, Draft, Opener, Roster};
pub(crate) use registry::Connectors;
pub(crate) use sweep::{desk, survey};
pub use vault::Vault;
pub(crate) use vault::{Opened, keep, open, read};
