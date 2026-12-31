//! Buffer, le premier connecteur de Diffusion (SV-370, SV-495), et les
//! chiffres de ses comptes, que la Vue d'ensemble montre comme l'accueil
//! du site : les totaux d'une période de 7 ou 30 jours, et le classement
//! des comptes par score, avec leur tendance.
//!
//! Le calcul est pur (`board.rs`, `rank.rs`) et se fait sur une relève
//! ([`Survey`](survey::Survey)) déjà rapportée. Les lectures et les gestes
//! (`client.rs`, `post.rs`) passent par le port [`Graphql`], que
//! l'adaptateur [`BufferHttps`] implémente et que les épreuves
//! remplacent ; `connector.rs` les porte au port commun des connecteurs
//! (`crate::connector`). Le [`Relay`] fait partir relèves et gestes sur le
//! runtime du binaire, jamais sur le fil de la fenêtre. Les clés
//! ([`BufferKeys`]) se jugent ici et se gardent au trousseau
//! (`connector/vault.rs`).

mod board;
mod client;
mod connector;
mod daily;
pub(crate) mod envelope;
mod harvest;
pub(crate) mod https;
mod keys;
pub(crate) mod paris;
mod port;
mod post;
mod rank;
mod relay;
mod survey;
#[cfg(test)]
pub(crate) mod tests;
pub(crate) mod wire;

pub(crate) use board::{Board, Line, Period, compute};
pub(crate) use daily::{Daily, Day, Measure, best, daily, day_of, sum};
pub(crate) use harvest::Harvest;
pub use https::BufferHttps;
pub use keys::BufferKeys;
pub(crate) use keys::KeyRefusal;
pub(crate) use paris::{rfc3339, stamp};
pub use port::{BufferError, Graphql, Reply};
pub use relay::Relay;
pub(crate) use relay::{Pending, Polled};
pub(crate) use survey::{Account, Failure, Media, Post, Sheet, Survey, buffer};
