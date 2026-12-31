//! Le port du trousseau : garder, relire et oublier la clé d'un
//! fournisseur, sous son nom de compte (`anthropic`, `mcp:<nom>`…). Le
//! trait est ici, chez celui qui le consomme ; `secret_tool.rs` l'implémente
//! sur le Secret Service du bureau, et les épreuves le remplacent par un
//! trousseau en mémoire.
//!
//! **Aucun repli sur un fichier** : un trousseau absent est dit tel quel,
//! et la clé n'est pas gardée.

use std::future::Future;
use std::pin::Pin;

use svarog_platform::secret::SecretString;

/// Ce qu'un appel au trousseau rend, un jour.
pub type Kept<'a, T> = Pin<Box<dyn Future<Output = Result<T, KeyringError>> + Send + 'a>>;

/// Le trousseau du système.
pub trait Keyring: Send + Sync + 'static {
    /// Pourquoi le trousseau ne servira pas, s'il ne servira pas : rien
    /// n'est lancé pour le savoir.
    fn absent(&self) -> Option<String>;

    /// Garde `secret` sous `account`, à la place de l'ancien.
    fn keep<'a>(&'a self, account: &'a str, secret: SecretString) -> Kept<'a, ()>;

    /// La clé gardée sous `account`, s'il y en a une.
    fn read<'a>(&'a self, account: &'a str) -> Kept<'a, Option<SecretString>>;

    /// Oublie la clé gardée sous `account` ; sans effet s'il n'y en a pas.
    fn forget<'a>(&'a self, account: &'a str) -> Kept<'a, ()>;
}

/// Ce qui empêche le trousseau de servir. Aucune variante ne porte la clé.
#[derive(Clone, Debug, PartialEq, Eq, thiserror::Error)]
pub enum KeyringError {
    /// Aucun trousseau sur ce poste.
    #[error("trousseau du système introuvable : {0}")]
    Absent(String),
    /// Le trousseau a refusé, ou n'a pas répondu.
    #[error("le trousseau refuse : {0}")]
    Refused(String),
}
