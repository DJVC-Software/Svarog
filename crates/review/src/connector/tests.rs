//! Les épreuves des connecteurs, sans réseau : le connecteur d'épreuve
//! (`proof.rs`) est un faux service en mémoire, que Diffusion sert comme
//! Buffer ; le trousseau est celui, en mémoire, des fournisseurs.

mod fiche;
mod migration;
pub(crate) mod proof;
mod publication;
mod sweep;
