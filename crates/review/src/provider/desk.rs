//! Les fournisseurs vus de la fenêtre : ce qui est branché, où en est
//! chacun, et les appels partis sur le runtime, jamais sur le fil de la
//! fenêtre. Un appel fini envoie son issue dans une file que la fenêtre
//! vide à l'image suivante ([`Providers::settle`]), puis la réveille.
//!
//! **Rien ne part sans un geste** : chaque appel naît d'un clic (Brancher,
//! Essayer, ou un envoi de SV-472 et SV-473), et un premier envoi vers un
//! fournisseur passe par sa confirmation (`consent.rs`).

mod act;
mod consent;
mod send;
mod terms;

use std::collections::BTreeMap;
use std::future::Future;
use std::path::PathBuf;
use std::pin::Pin;
use std::sync::Arc;

use tokio::runtime::Handle;
use tokio::sync::mpsc::{self, UnboundedReceiver, UnboundedSender};

use super::book::Book;
use super::error::ProviderError;
use super::http::Endpoints;
use super::keyring::{Keyring, KeyringError};
use super::port::Probe;
use super::settings::Drafts;
use crate::client::Wake;

pub use act::PlugRefusal;
use consent::Waiting;
pub use send::{Offer, Ticket};

/// Les fournisseurs que Réglages et l'onglet Générer (SV-472) se
/// partagent, sur le fil de la fenêtre.
pub type SharedProviders = std::rc::Rc<std::cell::RefCell<Providers>>;

/// Un appel à faire partir sur le runtime.
pub(crate) type Job = Box<dyn FnOnce() -> Pin<Box<dyn Future<Output = ()> + Send>> + Send>;

/// Où les fournisseurs travaillent.
#[derive(Clone, Debug)]
pub struct Setup {
    /// Les adresses des services.
    pub endpoints: Endpoints,
    /// Où un serveur MCP lancé tient son répertoire et son journal, et où
    /// la voix locale écrit ses WAV.
    pub work: PathBuf,
    /// Le programme de la voix locale, s'il est trouvé.
    pub local: Option<PathBuf>,
}

/// Où en est un fournisseur, depuis le dernier geste.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) enum State {
    /// Un appel est en vol ; ce qu'il fait.
    Busy(&'static str),
    /// Le dernier essai a répondu.
    Ready(Probe),
    /// Le dernier geste a échoué.
    Failed(ProviderError),
}

/// L'issue d'un appel parti.
pub(crate) enum Outcome {
    Kept(Result<(), KeyringError>),
    Forgotten(Result<(), KeyringError>),
    Tried(Result<Probe, ProviderError>),
}

/// Les fournisseurs du poste.
pub struct Providers {
    pub(super) runtime: Handle,
    pub(super) wake: Arc<dyn Wake>,
    pub(super) keyring: Arc<dyn Keyring>,
    pub(super) setup: Setup,
    pub(super) book: Book,
    /// Vrai si le livre a changé depuis qu'il a été rendu à écrire.
    pub(super) changed: bool,
    pub(super) states: BTreeMap<String, State>,
    pub(super) sender: UnboundedSender<(String, Outcome)>,
    pub(super) events: UnboundedReceiver<(String, Outcome)>,
    /// L'envoi qui attend sa confirmation.
    pub(super) waiting: Option<Waiting>,
    /// Ce que Réglages tape et dit entre deux images.
    pub(super) drafts: Drafts,
}

impl std::fmt::Debug for Providers {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("Providers")
            .field("book", &self.book)
            .field("states", &self.states)
            .finish_non_exhaustive()
    }
}

impl Providers {
    /// Les fournisseurs que `book` retient, leurs clés dans `keyring`,
    /// leurs appels sur `runtime`, qui réveillent la fenêtre par `wake`.
    #[must_use]
    pub fn new(
        runtime: Handle,
        keyring: Arc<dyn Keyring>,
        wake: Arc<dyn Wake>,
        (book, setup): (Book, Setup),
    ) -> Self {
        let (sender, events) = mpsc::unbounded_channel();
        Self {
            runtime,
            wake,
            keyring,
            setup,
            book,
            changed: false,
            states: BTreeMap::new(),
            sender,
            events,
            waiting: None,
            drafts: Drafts::default(),
        }
    }

    /// Le livre à écrire, s'il a changé depuis la dernière fois.
    pub fn take_book(&mut self) -> Option<&Book> {
        std::mem::take(&mut self.changed).then_some(&self.book)
    }

    /// Range les issues arrivées depuis la dernière image.
    pub(crate) fn settle(&mut self) {
        while let Ok((account, outcome)) = self.events.try_recv() {
            let state = match outcome {
                Outcome::Kept(Ok(())) => {
                    self.book.plugged.insert(account.clone());
                    self.changed = true;
                    None
                }
                Outcome::Forgotten(Ok(())) => {
                    self.forget(&account);
                    None
                }
                Outcome::Kept(Err(error)) | Outcome::Forgotten(Err(error)) => {
                    Some(State::Failed(ProviderError::Keyring(error.to_string())))
                }
                Outcome::Tried(Ok(probe)) => Some(State::Ready(probe)),
                Outcome::Tried(Err(error)) => Some(State::Failed(error)),
            };
            match state {
                Some(state) => self.states.insert(account, state),
                None => self.states.remove(&account),
            };
        }
    }

    /// Débranche `account` : il n'est plus branché, ni listé s'il est un
    /// serveur MCP. Sa confirmation reste : c'est le même service.
    fn forget(&mut self, account: &str) {
        self.book.plugged.remove(account);
        self.book
            .servers
            .retain(|server| server.account() != account);
        self.changed = true;
    }

    /// L'appel `work`, prêt à partir : son issue va dans la file, puis
    /// réveille la fenêtre.
    fn job(&self, account: &str, work: impl Future<Output = Outcome> + Send + 'static) -> Job {
        let (sender, wake) = (self.sender.clone(), Arc::clone(&self.wake));
        let account = account.to_owned();
        Box::new(move || {
            Box::pin(async move {
                // Une fenêtre partie n'attend plus rien.
                let _gone = sender.send((account, work.await));
                wake.wake();
            })
        })
    }

    /// Fait partir `job` sur le runtime.
    fn spawn(&self, job: Job) {
        self.runtime.spawn(job());
    }
}
