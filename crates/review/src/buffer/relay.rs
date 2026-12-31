//! La relève hors du fil de la fenêtre (SV-370) : elle part sur le runtime
//! tokio du binaire, et sa réponse revient par un canal que la fenêtre lit
//! à l'image suivante, sans jamais attendre. La relève finie réveille la
//! fenêtre, comme le client MCP le fait de ses réponses : une fenêtre
//! immobile ne dessine pas, et la relève attendrait sinon le prochain
//! mouvement de souris.

use std::fmt;
use std::future::Future;
use std::sync::Arc;

use tokio::runtime::Handle;
use tokio::sync::oneshot::{self, error::TryRecvError};

use super::board::Period;
use super::connector::BufferConnector;
use super::port::Graphql;
use super::survey::Survey;
use crate::ayrshare::Ayrshare;
use crate::client::Wake;
use crate::connector::{self, Connectors, Keychain};
use crate::extension::Outlets;
use crate::mastodon::Mastodon;
use crate::uploadpost::UploadPost;
use crate::web::Web;
use crate::youtube::{Google, YouTube};
use crate::zernio::Zernio;

/// Ce qui fait partir les relèves, et tout appel à un connecteur : sur le
/// runtime, jamais sur le fil de la fenêtre.
#[derive(Clone)]
pub struct Relay {
    runtime: Handle,
    connectors: Connectors,
    wake: Arc<dyn Wake>,
    /// L'heure du poste, en secondes depuis l'époque Unix.
    clock: fn() -> i64,
}

impl fmt::Debug for Relay {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("Relay").finish_non_exhaustive()
    }
}

impl Relay {
    /// Les appels à Buffer par l'API que `graphql` joint, lancés sur
    /// `runtime`, qui réveillent la fenêtre par `wake` et se datent à
    /// `clock`. Buffer est le premier connecteur branché.
    #[must_use]
    pub fn new(
        runtime: Handle,
        graphql: Arc<dyn Graphql>,
        wake: Arc<dyn Wake>,
        clock: fn() -> i64,
    ) -> Self {
        let mut connectors = Connectors::default();
        connectors.plug(Arc::new(BufferConnector::new(graphql)));
        Self {
            runtime,
            connectors,
            wake,
            clock,
        }
    }

    /// Branche les réseaux ouverts (SV-497) et les services de
    /// programmation à API publique (SV-496) à côté de Buffer, leurs
    /// requêtes par `web`.
    #[must_use]
    pub fn with_networks(mut self, web: Arc<Web>) -> Self {
        self.connectors
            .plug(Arc::new(Mastodon::new(Arc::clone(&web))));
        self.connectors
            .plug(Arc::new(YouTube::new(Arc::clone(&web), Google::default())));
        self.connectors
            .plug(Arc::new(Zernio::new(Arc::clone(&web))));
        self.connectors
            .plug(Arc::new(UploadPost::new(Arc::clone(&web))));
        self.connectors.plug(Arc::new(Ayrshare::new(web)));
        self
    }

    /// Branche les connecteurs que des extensions fournissent (SV-498), à
    /// côté des autres.
    #[must_use]
    pub fn with_outlets(mut self, outlets: &Outlets) -> Self {
        self.replug(outlets);
        self
    }

    /// Remplace les connecteurs d'extension branchés par ceux de
    /// `outlets`, que Recharger vient de refaire (SV-507) ; les autres ne
    /// bougent pas.
    pub(crate) fn replug(&mut self, outlets: &Outlets) {
        self.connectors.unplug(crate::extension::outlet::is_outlet);
        for connector in outlets.connectors() {
            self.connectors.plug(connector);
        }
    }

    /// Branche `connector` à côté des autres (SV-495).
    #[cfg(test)]
    pub(crate) fn plug(&mut self, connector: Arc<dyn connector::Connector>) {
        self.connectors.plug(connector);
    }

    /// Lance la relève de `keys` ; ne bloque jamais.
    pub(crate) fn start(&self, keys: &Keychain) -> Pending<Survey> {
        let (connectors, keys) = (self.connectors.clone(), keys.clone());
        let at = self.now();
        let span = (at - Period::depth(), at);
        self.launch(async move { connector::survey(connectors, keys, span).await })
    }

    /// L'heure du poste.
    pub(crate) fn now(&self) -> i64 {
        (self.clock)()
    }

    /// Les connecteurs branchés, pour un appel à lancer.
    pub(crate) const fn connectors(&self) -> &Connectors {
        &self.connectors
    }

    /// Lance `work` sur le runtime ; sa fin réveille la fenêtre. Ne bloque
    /// jamais.
    pub(crate) fn launch<T: Send + 'static>(
        &self,
        work: impl Future<Output = T> + Send + 'static,
    ) -> Pending<T> {
        let (sender, receiver) = oneshot::channel();
        let wake = Arc::clone(&self.wake);
        self.runtime.spawn(async move {
            // Une fenêtre partie n'attend plus rien.
            let _gone = sender.send(work.await);
            wake.wake();
        });
        Pending(receiver)
    }
}

/// Un appel parti, qui rendra un `T`.
#[derive(Debug)]
pub(crate) struct Pending<T>(oneshot::Receiver<T>);

/// Où en est un appel parti.
#[derive(Debug)]
pub(crate) enum Polled<T> {
    Waiting,
    Done(T),
    /// La tâche est morte sans rien rendre : le runtime s'arrête.
    Lost,
}

impl<T> Pending<T> {
    /// Où en est l'appel ; ne bloque jamais.
    pub(crate) fn poll(&mut self) -> Polled<T> {
        match self.0.try_recv() {
            Ok(done) => Polled::Done(done),
            Err(TryRecvError::Empty) => Polled::Waiting,
            Err(TryRecvError::Closed) => Polled::Lost,
        }
    }
}
