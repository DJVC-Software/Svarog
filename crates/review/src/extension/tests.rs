//! Les épreuves des extensions : le manifeste jugé (`manifest.rs`), les
//! dossiers trouvés et la confiance retenue (`catalog.rs`), la sortie
//! bornée (`bounded.rs`), et la tâche d'une extension menée contre le
//! serveur bouchon du client (`running.rs`), et relancée par Recharger
//! (`reloading.rs`).

mod archives;
mod blocks;
mod bounded;
mod catalog;
mod cloning;
pub(crate) mod drawing;
pub(crate) mod effects;
mod installing;
pub(crate) mod managing;
mod manifest;
pub(crate) mod memory;
pub(crate) mod packages;
mod passages;
mod providing;
mod reloading;
mod removing;
mod running;
pub(crate) mod scratch;
mod settings;
mod shop;
