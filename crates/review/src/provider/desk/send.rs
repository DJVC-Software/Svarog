//! Ce que SV-472 (sons) et SV-473 (écriture) prennent des fournisseurs :
//! ceux qui sont branchés et savent faire une sorte, et l'envoi d'une
//! demande, qui rend un [`Ticket`] lu à chaque image sans jamais attendre.
//!
//! Un envoi passe par la même confirmation qu'un essai : le premier vers
//! un compte attend son « Envoyer ».

use tokio::sync::oneshot::{self, error::TryRecvError};

use super::{Providers, State};
use crate::provider::book::Server;
use crate::provider::catalog::Known;
use crate::provider::error::ProviderError;
use crate::provider::kind::{Ask, Capability, Made};
use crate::provider::mcp::Reach;
use crate::provider::port::generate;

/// Un fournisseur branché, tel qu'un choix le propose.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Offer {
    /// Le compte, que [`Providers::send`] attend.
    pub account: String,
    /// Le nom montré.
    pub name: String,
}

/// Un envoi parti, qui rendra ce que le fournisseur a fait.
#[derive(Debug)]
pub struct Ticket(oneshot::Receiver<Result<Made, ProviderError>>);

impl Ticket {
    /// Ce que l'envoi a rendu, s'il a fini ; ne bloque jamais. Un envoi
    /// refusé à sa confirmation rend [`ProviderError::Declined`].
    pub fn poll(&mut self) -> Option<Result<Made, ProviderError>> {
        match self.0.try_recv() {
            Ok(made) => Some(made),
            Err(TryRecvError::Empty) => None,
            Err(TryRecvError::Closed) => Some(Err(ProviderError::Declined)),
        }
    }
}

impl Providers {
    /// Les fournisseurs branchés qui savent faire `capability` ; un
    /// serveur MCP, une fois qu'un essai a retenu un de ses outils.
    #[must_use]
    pub fn able(&self, capability: Capability) -> Vec<Offer> {
        let known = Known::ALL
            .into_iter()
            .filter(|known| self.book.plugged.contains(known.account()))
            .filter(|known| known.capabilities().contains(&capability))
            .map(|known| Offer {
                account: known.account().to_owned(),
                name: known.name().to_owned(),
            });
        let servers = self.book.servers.iter().filter(|server| {
            matches!(self.states.get(&server.account()), Some(State::Ready(probe))
                if probe.tools.iter().any(|tool| tool.capability == capability))
        });
        known
            .chain(servers.map(|server| Offer {
                account: server.account(),
                name: server.name.clone(),
            }))
            .collect()
    }

    /// Envoie `ask` à `account` ; le premier envoi attend sa confirmation.
    pub fn send(&mut self, account: &str, ask: Ask) -> Ticket {
        let (sender, receiver) = oneshot::channel();
        let wiring = self.wiring(account);
        let owned = account.to_owned();
        let wake = std::sync::Arc::clone(&self.wake);
        let job: super::Job = Box::new(move || {
            Box::pin(async move {
                let made = match wiring.provider(&owned).await {
                    Ok(provider) => generate(provider.as_ref(), &ask).await,
                    Err(error) => Err(error),
                };
                // Qui attendait est parti : rien à lui dire.
                let _gone = sender.send(made);
                wake.wake();
            })
        });
        match self.destination(account) {
            Some(destination) => self.gate(account, destination, job),
            None => self.spawn(job),
        }
        Ticket(receiver)
    }

    /// Le serveur MCP de `account`, s'il en est un.
    pub(crate) fn server(&self, account: &str) -> Option<&Server> {
        self.book
            .servers
            .iter()
            .find(|server| server.account() == account)
    }

    /// Le nom et la destination d'un envoi vers `account`, que la
    /// confirmation montre ; aucun pour la voix locale, qui ne part pas.
    pub(super) fn destination(&self, account: &str) -> Option<(String, Vec<String>)> {
        if let Some(server) = self.server(account) {
            let destination = match &server.reach {
                Reach::Url(url) => vec!["joindre".into(), url.clone()],
                Reach::Command(command) => std::iter::once("lancer".to_owned())
                    .chain(command.iter().cloned())
                    .collect(),
            };
            return Some((server.name.clone(), destination));
        }
        let known = Known::ALL
            .into_iter()
            .find(|known| known.account() == account)?;
        let base = &self.setup.endpoints;
        let url = match known {
            Known::Anthropic => &base.anthropic,
            Known::OpenAi => &base.openai,
            Known::ElevenLabs => &base.elevenlabs,
            Known::LocalVoice => return None,
        };
        let destination = vec![
            "joindre".into(),
            url.clone(),
            "avec la clé du trousseau".into(),
        ];
        Some((known.name().to_owned(), destination))
    }
}
