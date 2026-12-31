//! Les épreuves des extensions : le manifeste jugé (`manifest.rs`), les
//! dossiers trouvés et la confiance retenue (`catalog.rs`), la sortie
//! bornée (`bounded.rs`), et la tâche d'une extension menée contre le
//! serveur bouchon du client (`running.rs`), et relancée par Recharger
//! (`reloading.rs`).

mod blocks;
mod bounded;
mod catalog;
pub(crate) mod drawing;
mod manifest;
pub(crate) mod memory;
mod providing;
mod reloading;
mod running;
mod settings;
