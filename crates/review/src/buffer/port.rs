//! Ce que la relève exige du réseau (SV-370) : porter une requête GraphQL
//! à Buffer avec une clé, et en rendre la réponse. Le trait est ici, chez
//! celui qui le consomme ; l'adaptateur https (`https.rs`) l'implémente,
//! et les épreuves le remplacent par un faux, sans réseau.

use std::future::Future;
use std::pin::Pin;

use svarog_platform::secret::SecretString;

/// Ce qu'une requête rend, un jour : le corps de la réponse.
pub type Reply<'a> = Pin<Box<dyn Future<Output = Result<Vec<u8>, BufferError>> + Send + 'a>>;

/// L'API GraphQL de Buffer.
pub trait Graphql: Send + Sync + 'static {
    /// Porte `body`, une requête GraphQL en JSON, avec `key` ; rend le
    /// corps de la réponse, ou ce que le statut HTTP en dit.
    fn post<'a>(&'a self, key: &'a SecretString, body: Vec<u8>) -> Reply<'a>;
}

/// Ce qui empêche une clé de rendre ses chiffres. Aucune variante ne porte
/// la clé : le message se montre dans l'onglet.
#[derive(Debug, thiserror::Error)]
pub enum BufferError {
    /// HTTP 401 : la clé est fausse, révoquée ou expirée.
    #[error("clé refusée par Buffer")]
    KeyRefused,
    /// Le réseau, le DNS ou le délai : la requête n'a pas eu de réponse.
    #[error("Buffer injoignable : {0}")]
    Unreachable(String),
    /// HTTP 429 : le quota de la clé est atteint.
    #[error("Buffer limite les requêtes, réessayer plus tard")]
    Throttled,
    /// HTTP 5xx.
    #[error("Buffer en panne (HTTP {0})")]
    Down(u16),
    /// Un autre statut d'échec.
    #[error("Buffer répond HTTP {0}")]
    Status(u16),
    /// Une réponse trop longue, ou qui n'a pas la forme attendue.
    #[error("réponse de Buffer illisible : {0}")]
    Unreadable(String),
    /// Une erreur GraphQL, dite par Buffer.
    #[error("Buffer refuse la requête : {0}")]
    Refused(String),
}
