//! Le registre des abonnés : une entrée par place, et le relais qu'elle
//! fait vivre.

use std::collections::HashMap;
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Arc, Mutex, MutexGuard, PoisonError};
use std::time::Duration;

use rmcp::{Peer, RoleServer};
use tokio::sync::Notify;
use tokio::task::AbortHandle;
use tokio::time::Instant;

use super::relay::Relay;

/// Ce qu'un abonnement survit sans aucune requête de sa session.
///
/// Au-dessus des 60 s au bout desquelles la conception de SV-276 fait
/// relire et réabonner la fenêtre de montage qui n'a rien appris : un
/// abonné vivant ne l'atteint pas. Au-dessous des 300 s au bout desquelles
/// `rmcp` ferme une session inactive : sans quoi le bail ne retirerait
/// rien que la fermeture ne retire déjà.
const LEASE: Duration = Duration::from_secs(180);

/// Les abonnés vivants, et de quoi tirer des places neuves.
#[derive(Default)]
pub(super) struct Hub {
    listeners: Mutex<HashMap<u64, Listener>>,
    next: AtomicU64,
}

/// Un abonné : de quoi réveiller son relais, et l'instant de la dernière
/// requête de sa session.
struct Listener {
    wake: Arc<Notify>,
    seen: Instant,
    relay: AbortHandle,
}

// Le relais ne vit que tant que son entrée : retirée, l'entrée l'arrête,
// quelle que soit la voie qui l'a retirée.
impl Drop for Listener {
    fn drop(&mut self) {
        self.relay.abort();
    }
}

impl Hub {
    /// Une place que le registre n'a jamais donnée.
    pub(super) fn place(&self) -> u64 {
        self.next.fetch_add(1, Ordering::Relaxed)
    }

    /// Abonne la place `id` par le pair de sa session ; une place déjà
    /// abonnée garde son relais, et son bail repart.
    pub(super) fn listen(self: &Arc<Self>, id: u64, peer: Peer<RoleServer>) {
        let mut listeners = self.table();
        if let Some(listener) = listeners.get_mut(&id) {
            listener.seen = Instant::now();
            return;
        }
        let wake = Arc::new(Notify::new());
        let relay = Relay::new(Arc::downgrade(self), id, peer, Arc::clone(&wake)).spawn();
        let seen = Instant::now();
        listeners.insert(id, Listener { wake, seen, relay });
    }

    /// Fait repartir le bail de la place `id`, si elle est abonnée.
    pub(super) fn renew(&self, id: u64) {
        if let Some(listener) = self.table().get_mut(&id) {
            listener.seen = Instant::now();
        }
    }

    /// Retire la place `id` ; rien si elle n'est pas abonnée.
    pub(super) fn forget(&self, id: u64) {
        let gone = self.table().remove(&id);
        // Le relais s'arrête hors du verrou du registre.
        drop(gone);
    }

    /// Retire la place `id` si son relais est encore celui que `wake`
    /// réveille : entre son envoi refusé et ce retrait, la session a pu se
    /// désabonner puis se réabonner, et l'entrée neuve n'est pas la sienne.
    pub(super) fn dropped(&self, id: u64, wake: &Arc<Notify>) {
        let mut listeners = self.table();
        let ours = listeners
            .get(&id)
            .is_some_and(|listener| Arc::ptr_eq(&listener.wake, wake));
        let gone = if ours { listeners.remove(&id) } else { None };
        drop(listeners);
        drop(gone);
    }

    /// Réveille le relais de chaque abonné sauf `except`, et retire ceux
    /// dont le bail est échu. N'attend rien.
    ///
    /// Le bail se juge ici, à l'écriture, et non par une minuterie : un
    /// abonné échu ne coûte rien tant que rien ne s'écrit, et sa session,
    /// qu'aucune notification ne relance plus, tombe d'elle-même au délai
    /// d'inactivité de `rmcp`.
    pub(super) fn touched(&self, except: u64) {
        let mut listeners = self.table();
        if listeners.is_empty() {
            return;
        }
        let now = Instant::now();
        listeners.retain(|_, listener| now.duration_since(listener.seen) < LEASE);
        for (id, listener) in listeners.iter() {
            if *id != except {
                listener.wake.notify_one();
            }
        }
    }

    /// Combien d'abonnés le registre tient.
    #[cfg(test)]
    pub(super) fn subscribed(&self) -> usize {
        self.table().len()
    }

    /// Le registre tenu, jusqu'à la chute de ce qui est rendu : une
    /// épreuve y fait attendre le réveil d'une écriture.
    #[cfg(test)]
    pub(super) fn held(&self) -> impl Sized + '_ {
        self.table()
    }

    fn table(&self) -> MutexGuard<'_, HashMap<u64, Listener>> {
        // Rien sous ce verrou ne laisse la table à moitié écrite : une
        // insertion, un retrait, une date. Une panique qui l'aurait
        // empoisonné n'a rien laissé d'incohérent, et le registre se
        // reprend tel quel plutôt que de priver toutes les sessions de
        // notification.
        self.listeners
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
    }
}
