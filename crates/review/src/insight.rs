//! L'analyse de ce qui marche dans ce qu'on publie (SV-435 à SV-438) :
//! la fiche et l'histoire de chaque post, gardées dans le cache de
//! Diffusion ; le lien d'un post publié depuis Svarog à son projet, et ce
//! que sa vidéo contient.
//!
//! Tout ici est du calcul sur des posts déjà relevés : aucune requête ne
//! part d'ici, et la seule lecture de disque est celle du `.svarog` à
//! côté d'un fichier publié (`link.rs`).
//!
//! Le catalogue des accroches, formats, tons, appels et structures, et
//! les profils de niche (SV-438, `catalog.rs`), nomment ce que fait un
//! post ; ses étiquettes viennent de la main, de l'agent (`agent.rs`) ou
//! des indices du catalogue (`cue.rs`, `guess.rs`).
//!
//! Les exports des réseaux (SV-440, `export.rs`) ajoutent à un post ce
//! que Buffer ne dit pas : durée et pourcentage vus, revisionnages,
//! sources de trafic (`watch.rs`).
//!
//! Les courbes de rétention seconde par seconde (SV-464, `curves.rs`) se
//! superposent à la timeline du projet de leur post.
//!
//! Le moteur (SV-436, `engine.rs`) compare les posts réduits à leurs
//! facteurs (`traits.rs`) : pur, déterministe, sans disque ni réseau.

pub(crate) mod agent;
pub(crate) mod archive;
mod axis;
pub(crate) mod catalog;
pub(crate) mod curves;
pub(crate) mod engine;
pub(crate) mod export;
pub(crate) mod forecasts;
pub(crate) mod guess;
pub(crate) mod labels;
mod lessons;
mod link;
pub(crate) mod places;
mod project;
pub(crate) mod published;
#[cfg(test)]
mod tests;
pub(crate) mod traits;
pub(crate) mod trials;
pub(crate) mod watch;

pub(crate) use archive::Archive;
pub use curves::Curves;
pub use lessons::Lessons;
pub(crate) use lessons::{Lesson, Taught, lessons};
pub(crate) use link::Link;
pub use places::Places;
pub(crate) use project::Video;
