//! Les fournisseurs de génération (SV-471) : l'endroit unique où l'on
//! branche, une fois, les services qui écrivent, disent, bruitent,
//! composent ou dessinent pour le montage — Anthropic (Claude), `OpenAI`
//! (GPT), `ElevenLabs`, la voix locale, ou tout serveur MCP. SV-472 (sons)
//! et SV-473 (écriture) s'y branchent.
//!
//! - `kind.rs` dit ce qu'on demande et ce qui revient, par sorte ;
//!   `port.rs` est le trait [`Provider`] que chaque adaptateur implémente,
//!   et `error.rs` ce qui l'empêche de répondre, sans jamais la clé.
//! - `http.rs` est le fil commun des services distants, sur le client
//!   https de Buffer ; `anthropic.rs`, `openai.rs`, `elevenlabs.rs` en
//!   sont les adaptateurs, `local.rs` la voix du poste, `mcp.rs` un serveur
//!   MCP lancé comme une extension (SV-407).
//! - `keyring.rs` est le port du trousseau, `secret_tool.rs` son
//!   adaptateur sur le Secret Service ; `book.rs` ce qui se retient sans
//!   clé ; `build.rs` construit l'adaptateur d'un compte au moment de
//!   l'appel.
//! - `desk.rs` tient l'état vu de la fenêtre, les gestes et les envois, et
//!   la confirmation d'un premier envoi ; `settings.rs` et `card.rs` sont
//!   la section de Réglages.

mod anthropic;
mod book;
mod build;
mod card;
mod catalog;
mod desk;
mod elevenlabs;
mod error;
mod http;
mod keyring;
mod kind;
mod local;
mod mcp;
mod openai;
mod port;
mod program;
mod secret_tool;
mod settings;
mod terms;
#[cfg(test)]
pub(crate) mod tests;

pub use book::{Book, Server};
pub use build::summon;
pub use catalog::Known;
pub use desk::{Offer, PlugRefusal, Providers, Setup, SharedProviders, Ticket};
pub use error::ProviderError;
pub use http::Endpoints;
pub use keyring::{Kept, Keyring, KeyringError};
pub use kind::{Ask, Capability, ImageAsk, Made, Media, SoundAsk, TextAsk};
pub use mcp::Reach;
pub use port::{Offered, Probe, Provider, Reply, Takes, generate};
pub use secret_tool::SecretTool;
pub use terms::{Billing, Terms, VoiceTerm};

/// Le programme de la voix locale dans le `PATH`, s'il y est.
#[must_use]
pub fn local_voice() -> Option<std::path::PathBuf> {
    program::find(local::PROGRAM)
}
