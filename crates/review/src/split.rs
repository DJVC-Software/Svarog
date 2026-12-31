//! Les fenêtres détachées (SV-456) : un onglet de la barre, ou un panneau
//! du montage, ouvert dans sa propre fenêtre native, sur un autre écran.
//!
//! **Une seule application, aucune copie.** egui 0.36 ouvre plusieurs
//! fenêtres natives (viewports) dans le même processus. Chaque fenêtre
//! détachée est un viewport *immédiat* (`show_viewport_immediate`) : son
//! dessin est appelé pendant l'image de sa fenêtre mère, avec un emprunt
//! de l'état que celle-ci tient déjà. Les onglets, la fenêtre de montage,
//! sa sélection, sa tête de lecture et son historique sont donc les mêmes
//! objets dans toutes les fenêtres, et le client du serveur reste un seul.
//! Un viewport *différé* demanderait un rappel `Send + Sync + 'static` :
//! l'état passerait derrière un `Arc<Mutex<_>>`, et la fenêtre (son
//! client, ses textures, son lecteur) n'est pas faite pour être partagée
//! entre fils. Le prix de l'immédiat — chaque fenêtre redessinée avec les
//! autres — est celui d'une interface qui ne dessine qu'à l'événement.
//!
//! **La disposition se garde** avec le réglage des onglets (`onglets.json`,
//! [`Layout`]) : ce qui est détaché, la taille et la position de chaque
//! fenêtre. Une position hors des écrans branchés revient sur l'écran
//! principal ([`Screens`]).
//!
//! **Le clavier suit le focus.** Le système ne donne les touches qu'à la
//! fenêtre qui a le focus ; celles qu'un panneau détaché ne prend pas sont
//! relayées aux autres fenêtres du montage (`relay.rs`), où leurs
//! raccourcis se lisent. Échap, dans une fenêtre détachée où rien d'autre
//! ne le prend, rattache tout.
//!
//! **Fermer une fenêtre détachée la rattache.** Sans affichage capable de
//! plusieurs fenêtres (les épreuves `egui_kittest`), egui les dessine en
//! fenêtres flottantes dans la principale, par le même code.

pub(crate) mod board;
mod layout;
pub(crate) mod native;
mod pane;
pub(crate) mod relay;
mod screens;
pub(crate) mod tear;
#[cfg(test)]
mod tests;

pub use layout::{Layout, Placement};
pub(crate) use pane::PANELS;
pub use pane::Pane;
pub use screens::{Screens, screen};
