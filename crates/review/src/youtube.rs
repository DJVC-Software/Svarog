//! `YouTube`, publié directement (SV-497), par l'API de données v3 : un
//! client OAuth que l'utilisateur crée lui-même et un consentement par
//! redirection locale (`oauth.rs`, `loopback.rs`), la clé lue dans
//! `key.rs`, les requêtes et leur jugement dans `api.rs`, les ressources
//! lues dans `wire.rs`, la chaîne et ses vidéos dans `read.rs`, l'envoi
//! résumable et la miniature dans `upload.rs`, le port dans
//! `connector.rs`. Guide pas à pas : `docs/diffusion/youtube.md`.

mod api;
mod connector;
mod key;
mod loopback;
mod oauth;
mod read;
#[cfg(test)]
mod tests;
mod upload;
mod wire;

pub(crate) use api::Google;
pub(crate) use connector::YouTube;
