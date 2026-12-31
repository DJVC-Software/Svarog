//! L'adaptateur d'un compte, construit au moment de l'appel : la clé lue
//! dans le trousseau juste avant de partir, jamais gardée par la fenêtre.
//!
//! **Hors de la fenêtre** ([`summon`], SV-472) : le serveur MCP de Svarog,
//! un autre processus, relit le livre des fournisseurs (sans clé) et le
//! même trousseau. Il ne joint qu'un compte branché dans la fenêtre, et
//! vers qui un premier envoi y a été confirmé : la confirmation reste un
//! geste de l'utilisateur, jamais celui d'un agent.

use std::sync::Arc;

use svarog_platform::secret::SecretString;

use super::anthropic::Anthropic;
use super::book::{Book, Server};
use super::catalog::Known;
use super::desk::Setup;
use super::elevenlabs::ElevenLabs;
use super::error::ProviderError;
use super::keyring::Keyring;
use super::local::LocalVoice;
use super::mcp::McpServer;
use super::openai::OpenAi;
use super::port::Provider;

/// De quoi construire l'adaptateur d'un compte, hors de la fenêtre.
pub(crate) struct Wiring {
    pub keyring: Arc<dyn Keyring>,
    pub setup: Setup,
    /// Le serveur MCP, si le compte en est un.
    pub server: Option<Server>,
}

impl Wiring {
    /// L'adaptateur de `account`, sa clé lue au trousseau.
    pub(crate) async fn provider(self, account: &str) -> Result<Box<dyn Provider>, ProviderError> {
        if let Some(server) = &self.server {
            let token = if server.token {
                Some(self.key(account).await?)
            } else {
                None
            };
            let journal = self.setup.work.join(format!("{}.log", server.name));
            let places = (self.setup.work.clone(), journal);
            return Ok(Box::new(McpServer::new(&server.reach, token, places)));
        }
        let known = Known::ALL
            .into_iter()
            .find(|known| known.account() == account)
            .ok_or_else(|| ProviderError::Incomplete(format!("fournisseur inconnu : {account}")))?;
        let base = &self.setup.endpoints;
        Ok(match known {
            Known::Anthropic => Box::new(Anthropic::new(&base.anthropic, self.key(account).await?)),
            Known::OpenAi => Box::new(OpenAi::new(&base.openai, self.key(account).await?)),
            Known::ElevenLabs => {
                Box::new(ElevenLabs::new(&base.elevenlabs, self.key(account).await?))
            }
            Known::LocalVoice => Box::new(LocalVoice::new(
                self.setup.local.clone(),
                self.setup.work.clone(),
            )),
        })
    }

    /// La clé de `account`, ou ce qui l'empêche d'être lue.
    async fn key(&self, account: &str) -> Result<SecretString, ProviderError> {
        self.keyring
            .read(account)
            .await
            .map_err(|error| ProviderError::Keyring(error.to_string()))?
            .ok_or(ProviderError::NoKey)
    }
}

/// L'adaptateur de `account` hors de la fenêtre, d'après `book`, sa clé
/// lue dans `keyring` ; ses appels travaillent sous `setup`.
///
/// # Errors
///
/// [`ProviderError::Unplugged`] si le compte n'est pas branché,
/// [`ProviderError::Unconfirmed`] si son premier envoi n'a jamais été
/// confirmé, ou ce qui empêche sa clé d'être lue.
pub async fn summon(
    account: &str,
    book: &Book,
    setup: Setup,
    keyring: Arc<dyn Keyring>,
) -> Result<Box<dyn Provider>, ProviderError> {
    if !book.plugged.contains(account) {
        return Err(ProviderError::Unplugged);
    }
    // La voix locale ne part nulle part : rien à confirmer.
    let local = account == Known::LocalVoice.account();
    if !local && !book.consents.contains(account) {
        return Err(ProviderError::Unconfirmed);
    }
    let server = book
        .servers
        .iter()
        .find(|server| server.account() == account)
        .cloned();
    let wiring = Wiring {
        keyring,
        setup,
        server,
    };
    wiring.provider(account).await
}
