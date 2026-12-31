//! Publier sur les comptes des connecteurs (SV-372, SV-495), comme la page
//! « Comptes » du site : la saisie et ce qui la refuse d'avance
//! (`request.rs`), le corps d'un post pour Buffer (`body.rs`), les comptes
//! et les posts suivis (`desk.rs`), et l'envoi (`send.rs`), qui dépose
//! d'abord chaque fichier sur le site Svarog : le service va le chercher à
//! une adresse publique.
//!
//! Le dépôt est derrière le port [`Uploader`], que l'adaptateur
//! [`SiteHttps`] implémente et que les épreuves remplacent ; le post passe
//! par le connecteur du compte, comme la relève des chiffres, et part
//! comme elle sur le runtime du binaire.

pub(crate) mod body;
mod desk;
mod https;
mod request;
mod send;
mod site;
#[cfg(test)]
pub(crate) mod tests;
mod upload;

pub(crate) use body::Asset;
pub(crate) use desk::{Desk, Pack, Queued};
pub use https::SiteHttps;
pub(crate) use request::{CAPTION_MAX, Kind, Media, Request};
pub(crate) use send::{Sending, Sent, send};
pub use site::SiteConfig;
pub(crate) use site::SiteRefusal;
pub use upload::{Links, UploadError, Uploader, Uploading};
