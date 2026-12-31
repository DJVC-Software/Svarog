//! La place d'une session dans le registre des abonnés.

use std::sync::Arc;

use rmcp::{Peer, RoleServer};

use super::hub::Hub;

/// La place d'une session : une par session, partagée par les clones du
/// serveur de cette session, retirée du registre quand le dernier tombe.
pub(crate) struct Slot {
    id: u64,
    hub: Arc<Hub>,
}

impl Slot {
    /// La première place d'un registre neuf.
    #[must_use]
    pub(crate) fn first() -> Arc<Self> {
        Self::on(Arc::new(Hub::default()))
    }

    /// Une place neuve, dans le même registre que celle-ci.
    #[must_use]
    pub(crate) fn sibling(&self) -> Arc<Self> {
        Self::on(Arc::clone(&self.hub))
    }

    /// Abonne la session de cette place par son pair ; déjà abonnée, son
    /// bail repart.
    pub(crate) fn listen(&self, peer: Peer<RoleServer>) {
        self.hub.listen(self.id, peer);
    }

    /// Le numéro de la place, que le journal des appels donne pour
    /// session (SV-493) : unique dans le processus, jamais réattribué.
    pub(crate) fn number(&self) -> u64 {
        self.id
    }

    /// Fait repartir le bail de cette place, si elle est abonnée.
    pub(crate) fn renew(&self) {
        self.hub.renew(self.id);
    }

    /// Désabonne la session de cette place ; rien si elle ne l'était pas.
    pub(crate) fn forget(&self) {
        self.hub.forget(self.id);
    }

    /// Dit aux abonnés des autres places que le projet a changé.
    pub(crate) fn touched(&self) {
        self.hub.touched(self.id);
    }

    /// Combien d'abonnés le registre de cette place tient.
    #[cfg(test)]
    pub(crate) fn subscribed(&self) -> usize {
        self.hub.subscribed()
    }

    /// Le registre de cette place, tenu jusqu'à la chute de ce qui est rendu.
    #[cfg(test)]
    pub(crate) fn registry(&self) -> impl Sized + '_ {
        self.hub.held()
    }

    fn on(hub: Arc<Hub>) -> Arc<Self> {
        Arc::new(Self {
            id: hub.place(),
            hub,
        })
    }
}

// La chute du dernier clone du serveur d'une session — DELETE, délai
// d'inactivité, transport fermé, fin de stdin — est la fin de sa place,
// et de son abonnement avec elle : sans quoi le registre fuirait d'une
// entrée par session fermée.
impl Drop for Slot {
    fn drop(&mut self) {
        self.hub.forget(self.id);
    }
}
