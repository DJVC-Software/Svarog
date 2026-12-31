//! Ce que la tâche de l'attache remet à la fenêtre : la réponse de chaque
//! appel, et ce que le serveur dit sans qu'on le lui demande (SV-276).
//!
//! **La notification de la ressource du projet ne s'empile pas.** Sur le
//! serveur partagé, le serveur notifie à la fenêtre chaque écriture d'une
//! autre session (ADR 0017), et un agent qui écrit sans pause en enverrait
//! des milliers par seconde. La file des réponses grossirait d'autant tant
//! que la fenêtre ne dessine pas, réduite ou cachée. Une notification ne
//! dit que « relis » : elle lève un drapeau que le [`Link`](super::Link)
//! remet en [`Delivery::Changed`] une fois sa file vide, et ne réveille la
//! fenêtre qu'en le levant.
//!
//! **Seule la ressource du projet est suivie.** La fenêtre ne s'abonne à
//! rien d'autre (`current.rs`) ; une notification sur une autre adresse ne
//! dit rien de ce qu'elle montre.

use std::future::Future;
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};

use rmcp::ClientHandler;
use rmcp::model::ResourceUpdatedNotificationParam;
use rmcp::service::{MaybeSendFuture, NotificationContext, RoleClient};
use tokio::sync::mpsc::UnboundedSender;

use super::{Wake, current};
use crate::domain::Delivery;

/// Le chemin des réponses et des notifications vers la fenêtre.
pub(super) struct Outbox<W> {
    pub(super) sender: UnboundedSender<Delivery>,
    /// Le drapeau que le [`Link`](super::Link) lit après sa file.
    pub(super) changed: Arc<AtomicBool>,
    pub(super) wake: W,
}

impl<W: Wake> Outbox<W> {
    /// Remet la réponse d'un appel, ou ce qui est arrivé au serveur.
    pub(super) fn deliver(&self, delivery: Delivery) {
        // La réponse d'abord, le réveil ensuite : réveillée avant, la
        // fenêtre relirait une file encore vide et se rendormirait. Une
        // file fermée est une fenêtre partie : personne à réveiller.
        if self.sender.send(delivery).is_ok() {
            self.wake.wake();
        }
    }

    /// Le serveur a notifié que le projet a changé.
    fn changed(&self) {
        // Le drapeau d'abord, le réveil ensuite, et seulement s'il n'était
        // pas levé : levé, la fenêtre a déjà un réveil qui l'attend.
        if !self.sender.is_closed() && !self.changed.swap(true, Ordering::AcqRel) {
            self.wake.wake();
        }
    }
}

/// Ce que le serveur peut dire à la fenêtre sans qu'elle le lui demande.
pub(super) struct ReviewClient<W> {
    pub(super) outbox: Arc<Outbox<W>>,
}

impl<W: Wake> ClientHandler for ReviewClient<W> {
    /// Une autre session — l'agent — a changé le projet ouvert sur le
    /// serveur partagé. En attache enfant, rien ne l'envoie : la fenêtre ne
    /// s'y abonne pas, et son serveur n'a qu'elle pour client.
    fn on_resource_updated(
        &self,
        params: ResourceUpdatedNotificationParam,
        _context: NotificationContext<RoleClient>,
    ) -> impl Future<Output = ()> + MaybeSendFuture + '_ {
        if params.uri == current::PROJECT {
            self.outbox.changed();
        }
        std::future::ready(())
    }
}
