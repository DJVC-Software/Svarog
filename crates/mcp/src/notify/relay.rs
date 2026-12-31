//! Le relais d'un abonné : une tâche qui attend un réveil, puis envoie la
//! notification au pair de sa session, au plus une fois par [`PACE`].

use std::sync::{Arc, Weak};
use std::time::Duration;

use rmcp::model::ResourceUpdatedNotificationParam;
use rmcp::{Peer, RoleServer};
use tokio::sync::Notify;
use tokio::task::AbortHandle;

use super::hub::Hub;
use crate::resources::PROJECT_URI;

/// Le moins de temps entre deux notifications à un même abonné.
///
/// Sous un agent qui écrit sans pause, un relais qui enverrait à chaque
/// réveil enverrait une notification par écriture, plus d'un millier par
/// seconde, chacune par tout le chemin d'envoi — le canal du pair, la
/// tâche de la session, le flux SSE — sur l'exécuteur où les appels de
/// l'agent sont servis ; la fenêtre de montage, qui ne relit qu'une fois
/// par quart de seconde (`crates/review/src/client/tenure.rs`), en jetait
/// presque toutes. Le relais attend donc ce délai après chaque envoi, et
/// les réveils qui y tombent se fondent en un seul envoi à son terme :
/// rien n'est perdu, une notification ne disant que « relis », et
/// l'écriture la plus tardive est dite au plus un quart de seconde après.
const PACE: Duration = Duration::from_millis(250);

/// Ce que la tâche d'un abonné tient.
///
/// Le registre en `Weak` : c'est lui qui tient le relais, par l'arrêt de
/// sa tâche, et non l'inverse.
pub(super) struct Relay {
    hub: Weak<Hub>,
    id: u64,
    peer: Peer<RoleServer>,
    wake: Arc<Notify>,
}

impl Relay {
    /// Le relais de la place `id`, qui envoie à `peer` quand `wake` sonne.
    pub(super) const fn new(
        hub: Weak<Hub>,
        id: u64,
        peer: Peer<RoleServer>,
        wake: Arc<Notify>,
    ) -> Self {
        Self {
            hub,
            id,
            peer,
            wake,
        }
    }

    /// Lance le relais, et rend de quoi l'arrêter.
    pub(super) fn spawn(self) -> AbortHandle {
        tokio::spawn(self.run()).abort_handle()
    }

    /// Un envoi par réveil, au plus un par [`PACE`], jusqu'au premier envoi
    /// refusé.
    ///
    /// Un réveil sonné pendant un envoi, ou pendant le délai qui le suit,
    /// attend le suivant, et plusieurs ne font qu'un : c'est ce qui borne
    /// ce qu'un abonné bloqué accumule, et ce qu'un abonné qui lit reçoit.
    async fn run(self) {
        loop {
            self.wake.notified().await;
            let updated = ResourceUpdatedNotificationParam::new(PROJECT_URI);
            if let Err(error) = self.peer.notify_resource_updated(updated).await {
                // L'erreur meurt ici, à la frontière de la tâche : aucune
                // écriture ne l'attend, et la session qui l'a perdue n'a
                // plus de flux où la recevoir.
                tracing::debug!(session = self.id, %error, "abonné perdu à l'envoi");
                if let Some(hub) = self.hub.upgrade() {
                    hub.dropped(self.id, &self.wake);
                }
                return;
            }
            tokio::time::sleep(PACE).await;
        }
    }
}
