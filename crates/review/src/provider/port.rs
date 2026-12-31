//! Le port d'un fournisseur de génération : ce qu'il sait faire, un appel
//! minimal pour l'essayer, et une génération par sorte. Chaque adaptateur
//! (`anthropic.rs`, `openai.rs`, `elevenlabs.rs`, `local.rs`, `mcp.rs`)
//! l'implémente ; les épreuves le remplacent par un faux.
//!
//! Une sorte que l'adaptateur ne sait pas faire rend
//! [`ProviderError::Unsupported`] : les méthodes par défaut le disent, et
//! chaque adaptateur ne surcharge que les siennes.

use std::future::Future;
use std::pin::Pin;

use super::error::ProviderError;
use super::kind::{Ask, Capability, ImageAsk, Made, Media, SoundAsk, TextAsk};

/// Ce qu'un appel rend, un jour.
pub type Reply<'a, T> = Pin<Box<dyn Future<Output = Result<T, ProviderError>> + Send + 'a>>;

/// Un outil d'un serveur MCP que Svarog retient, et la sorte qu'il rend.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Offered {
    /// Le nom que `tools/call` attend.
    pub name: String,
    /// Le nom montré.
    pub title: String,
    /// La sorte qu'il rend, devinée à ses mots.
    pub capability: Capability,
    /// Ce que son schéma lui laisse régler.
    pub takes: Takes,
}

/// Les réglages qu'un outil MCP prend, lus dans les champs de son schéma
/// (SV-472) : ce que la fenêtre propose et ce que l'appel lui passe.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Takes {
    /// Une voix (`voice_id`, `voice`).
    pub voice: bool,
    /// Une durée (`duration_seconds`).
    pub duration: bool,
    /// Un son d'exemple, par son chemin (`reference`, `audio_path`…).
    pub reference: bool,
}

/// Ce qu'un essai a appris du fournisseur.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Probe {
    /// Une ligne pour la carte : modèles vus, abonnement, version.
    pub said: String,
    /// Les outils retenus, pour un serveur MCP ; aucun sinon.
    pub tools: Vec<Offered>,
}

/// Un fournisseur de génération.
pub trait Provider: Send + Sync + 'static {
    /// Un appel minimal, gratuit quand le service en a un : lister ses
    /// modèles, lire son compte.
    fn probe(&self) -> Reply<'_, Probe>;

    /// Écrit ce que `ask` demande.
    fn text<'a>(&'a self, ask: &'a TextAsk) -> Reply<'a, String> {
        let _ = ask;
        unsupported()
    }

    /// Rend le son que `ask` décrit.
    fn sound<'a>(&'a self, ask: &'a SoundAsk) -> Reply<'a, Media> {
        let _ = ask;
        unsupported()
    }

    /// Rend l'image que `ask` décrit.
    fn image<'a>(&'a self, ask: &'a ImageAsk) -> Reply<'a, Media> {
        let _ = ask;
        unsupported()
    }
}

/// Le refus d'une sorte que l'adaptateur ne sait pas faire.
fn unsupported<'a, T: 'a>() -> Reply<'a, T> {
    Box::pin(async { Err(ProviderError::Unsupported) })
}

/// La demande `ask` portée à `provider`, quelle qu'en soit la sorte.
///
/// # Errors
///
/// Celle du fournisseur.
pub async fn generate(provider: &dyn Provider, ask: &Ask) -> Result<Made, ProviderError> {
    match ask {
        Ask::Text(ask) => provider.text(ask).await.map(Made::Text),
        Ask::Sound(ask) => provider.sound(ask).await.map(Made::Sound),
        Ask::Image(ask) => provider.image(ask).await.map(Made::Image),
    }
}
