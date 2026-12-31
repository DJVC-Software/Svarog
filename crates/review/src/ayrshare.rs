//! Ayrshare, service de programmation (SV-496) : une clé d'API de son
//! tableau de bord, sur une offre payante (Premium dès 149 $ par mois).
//! Les requêtes et leur jugement sont dans `api.rs`, les comptes dans
//! `roster.rs`, la file et les chiffres dans `read.rs`, l'envoi dans
//! `send.rs`, le port dans `connector.rs`. Documentation lue le
//! 26/12/2026 : <https://www.ayrshare.com/docs/apis/overview>.

mod api;
mod connector;
mod read;
mod roster;
mod send;
#[cfg(test)]
mod tests;

pub(crate) use connector::Ayrshare;
