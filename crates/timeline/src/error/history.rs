//! Règles de l'historique et leur violation : ce que défaire et refaire
//! exigent de ce qui a été fait.
//!
//! Un sous-enum de [`Error`](crate::Error), qui l'enveloppe par
//! [`Error::History`](crate::Error::History), comme les règles des liens :
//! les règles de l'historique se lisent ensemble, et `error.rs` reste à sa
//! taille.

/// Règle de l'historique violée.
#[derive(Debug, Clone, Copy, PartialEq, Eq, thiserror::Error)]
pub enum HistoryError {
    /// Défaire demande une opération faite et pas encore défaite : sans,
    /// il n'y a rien à défaire.
    #[error("rien à défaire")]
    NothingToUndo,
    /// Refaire demande une opération défaite et rien de fait depuis : une
    /// opération nouvelle ferme ce qui pouvait se refaire.
    #[error("rien à refaire")]
    NothingToRedo,
}
