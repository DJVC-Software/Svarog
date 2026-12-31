//! Le connecteur d'une extension, mené par le port contre une extension
//! en mémoire : le serveur bouchon du client (`client/tests/stub.rs`)
//! tient le rôle de l'extension et note chaque appel.

pub(crate) mod carnet;
mod plugging;
