//! Mastodon, publié directement (SV-497) : un jeton d'accès que
//! l'utilisateur crée sur son instance, collé avec l'adresse de
//! l'instance (`key.rs`). Les requêtes et leur jugement sont dans
//! `api.rs`, les entités lues dans `wire.rs`, l'envoi d'un média dans
//! `media.rs`, les posts et la file dans `read.rs`, le port dans
//! `connector.rs`. Documentation lue le 25/12/2026 :
//! <https://docs.joinmastodon.org/methods/>.

mod api;
mod connector;
mod key;
mod media;
mod read;
#[cfg(test)]
mod tests;
mod wire;

pub(crate) use connector::Mastodon;
