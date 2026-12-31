//! Zernio (ex-Late), service de programmation (SV-496) : une clé d'API
//! collée dans Connexions, les comptes que l'utilisateur a reliés chez
//! Zernio. Les requêtes et leur jugement sont dans `api.rs`, les entités
//! lues dans `wire.rs`, les comptes, la file et les chiffres dans
//! `read.rs`, le port dans `connector.rs`. Documentation lue le
//! 26/12/2026 : <https://docs.zernio.com/llms.txt> et la spécification
//! <https://zernio.com/openapi-v2.json>.

mod api;
mod connector;
mod read;
#[cfg(test)]
mod tests;
mod wire;

pub(crate) use connector::Zernio;
