//! Le port de la génération de sons (SV-472) : `media_import {generate}`
//! demande une voix, un bruitage ou une musique à un fournisseur branché
//! dans la fenêtre, puis importe le fichier rendu.
//!
//! **Le trait est ici, chez celui qui le consomme** ; le binaire
//! l'implémente sur les fournisseurs de la fenêtre (SV-471), qu'il relit
//! d'après leur livre sans clé et le trousseau du système. Ce crate ne
//! connaît ni les services, ni leurs clés : une demande nomme un compte,
//! un refus ne porte jamais la clé.

use std::future::Future;
use std::path::PathBuf;
use std::pin::Pin;

/// Ce qu'on demande : la sorte de son.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SoundKind {
    /// Une voix qui dit `prompt`.
    Voice,
    /// Un bruitage que `prompt` décrit.
    Effect,
    /// Une musique que `prompt` décrit.
    Music,
}

/// Une demande de génération.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SoundRequest {
    /// Voix, bruitage ou musique.
    pub kind: SoundKind,
    /// Le compte du fournisseur, tel que Réglages › Fournisseurs le
    /// branche : `elevenlabs`, `openai`, `local`, `mcp:<nom>`.
    pub provider: String,
    /// La phrase à dire, ou la description du son.
    pub prompt: String,
    /// La voix, telle que le fournisseur la nomme.
    pub voice: Option<String>,
    /// La durée voulue, en millisecondes.
    pub millis: Option<u32>,
    /// Un son d'exemple, déjà jugé sous une racine.
    pub reference: Option<PathBuf>,
}

/// Ce que le fournisseur a rendu.
#[derive(Clone, PartialEq, Eq)]
pub struct Generated {
    /// Le fichier son.
    pub bytes: Vec<u8>,
    /// Son type MIME.
    pub mime: String,
    /// Le coût, en clair, quand le fournisseur l'annonce.
    pub cost: Option<String>,
}

impl std::fmt::Debug for Generated {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("Generated")
            .field("bytes", &self.bytes.len())
            .field("mime", &self.mime)
            .finish_non_exhaustive()
    }
}

/// Ce qui empêche une génération. Aucune variante ne porte de clé.
#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
pub enum GenerateError {
    /// Le compte n'est pas branché dans la fenêtre.
    #[error("{0} n'est pas branché : le brancher dans Réglages › Fournisseurs de la fenêtre")]
    Unplugged(String),
    /// Le premier envoi vers ce compte n'a jamais été confirmé dans la
    /// fenêtre : la confirmation est le geste de l'utilisateur.
    #[error("premier envoi vers {0} jamais confirmé : l'essayer une fois depuis la fenêtre")]
    Unconfirmed(String),
    /// Le fournisseur ne prend pas de son d'exemple.
    #[error("ce fournisseur ne prend pas de son d'exemple")]
    NoExample,
    /// Le fournisseur a refusé, ou n'a pas répondu ; ce qu'il en dit.
    #[error("{0}")]
    Failed(String),
}

/// Ce qu'une génération rend, un jour.
pub type Generating<'a> =
    Pin<Box<dyn Future<Output = Result<Generated, GenerateError>> + Send + 'a>>;

/// Ce qui génère un son pour le serveur.
pub trait Generator: Send + Sync + 'static {
    /// Le son que `request` décrit.
    fn generate(&self, request: SoundRequest) -> Generating<'_>;
}
