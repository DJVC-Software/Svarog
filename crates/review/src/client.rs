//! Le client MCP de la fenêtre : il porte les appels du modèle au serveur,
//! et en rapporte les réponses (SV-240).
//!
//! La fenêtre tient un [`Link`] : elle y dépose l'appel que
//! [`Review::deliver`](crate::Review::deliver) lui rend, et y reprend les
//! réponses à l'image suivante, sans jamais attendre. Derrière, une seule
//! tâche tokio : la poignée de main `initialize`, puis la file des appels.
//! Deux attaches la lancent : un `svarog-mcp` que la fenêtre lance en
//! enfant (`child.rs`), ou le serveur partagé de l'agent, joint en HTTP
//! (`http.rs`).
//!
//! **Un appel en vol à la fois**, tenu ici par la forme de la boucle :
//! l'appel suivant n'est tiré de la file qu'une fois la réponse du
//! précédent remise. Le modèle n'en rend déjà qu'un ; la file garde la
//! règle quand même, et un appel déposé trop tôt attend son tour au lieu
//! de doubler celui qui est en vol. Une lecture est un seul appel du
//! modèle, une écriture aussi, et leurs requêtes partent l'une après
//! l'autre ; lesquelles, c'est l'attache qui le dit (`tenure.rs`).
//!
//! **Ce que la fenêtre partage avec le serveur de l'agent.** En attache
//! enfant, elle parle à son propre `svarog-mcp`, et aucun de ses appels
//! n'entre dans la file de celui de l'agent. Restent deux choses communes :
//! le verrou du projet, que son serveur tient de `project_open` à
//! `project_close`, le temps d'une lecture ou d'une écriture et d'aucune
//! image de la fenêtre, chacune menée d'un seul tenant ; le cache
//! des médias, que le binaire sépare en donnant à l'enfant le sien
//! (`SVAROG_CACHE_DIR`, `cmd/svarog-review`). Sur le serveur partagé
//! (ADR 0016), aucun verrou ne les sépare plus : la fenêtre lit et écrit
//! le projet que le processus tient, sans jamais le fermer, et ne l'ouvre
//! qu'à la lecture de l'attache, si on lui en a donné un et que le
//! processus n'en tient aucun (`shared.rs`). La file n'y suffit pas :
//! chaque outil y tient le `Mutex`
//! du service de projet pendant tout son appel, si bien qu'un seul appel
//! de la fenêtre fait attendre un appel de l'agent le temps qu'il dure. Un
//! appel en vol à la fois borne cette attente, il ne la supprime pas.
//!
//! **Ce que le serveur dit sans qu'on le lui demande** (SV-276). Sur le
//! serveur partagé, la fenêtre s'abonne à la ressource du projet
//! (`shared.rs`), et le serveur lui notifie chaque écriture d'une autre
//! session ; le [`Link`] la remet en [`Delivery::Changed`], que le modèle
//! accepte hors de tout appel. Une notification arrivée pendant qu'une
//! autre attend la fenêtre ne s'y ajoute pas : sous un agent qui écrit
//! sans pause, la file grossirait à chaque écriture tant que la fenêtre ne
//! dessine pas, réduite ou cachée, et le modèle n'a besoin que de savoir
//! qu'il y en a une. L'attache dit au [`Link`] à quel rythme la suivre
//! ([`Tenure::pace`]).

mod advice;
mod caption;
mod check;
mod child;
mod create;
mod current;
mod decode;
mod describe;
mod exchange;
mod export;
mod forecast;
mod frame;
mod glance;
mod held;
mod http;
mod hush;
mod import;
mod listing;
mod outbox;
mod patience;
mod play;
mod read;
mod shared;
mod still;
mod task;
mod tenure;
mod write;
// Le bouchon et son banc servent aussi aux épreuves de la fenêtre.
#[cfg(test)]
pub(crate) mod tests;

use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::Duration;

use rmcp::service::RoleClient;
use rmcp::transport::IntoTransport;
use tokio::runtime::Handle;
use tokio::sync::mpsc::{self, UnboundedReceiver, UnboundedSender};

use crate::domain::{Call, Delivery, Pace};
use outbox::{Outbox, ReviewClient};

pub use child::{ChildServer, SpawnError, Spawned, attach_child};
pub use http::{
    HttpError, HttpServer, ServeError, Served, ServedServer, ServerUrl, UrlError, attach_http,
    attach_served,
};
pub(crate) use tenure::Tenure;

/// Ce que l'adaptateur appelle quand une réponse attend la fenêtre.
///
/// La fenêtre ne lit sa file qu'à l'image suivante, et une fenêtre
/// immobile ne dessine pas : sans réveil, une réponse attendrait le
/// prochain mouvement de souris. Le trait appartient à l'adaptateur, qui
/// l'appelle ; la fenêtre le tient par son contexte egui.
pub trait Wake: Send + Sync + 'static {
    /// Demande à la fenêtre de relire sa file.
    fn wake(&self);
}

/// Ce que la fenêtre tient de son serveur : la file des appels, celle des
/// réponses, la notification qui attend, et le rythme auquel la suivre.
///
/// Les deux files sont sans borne parce que leur contenu l'est : le modèle
/// n'a qu'un appel en vol, et chaque appel rend une réponse, plus l'avis
/// de la perte du serveur. Les notifications n'y entrent pas : une seule
/// attend à la fois.
#[derive(Debug)]
pub struct Link {
    calls: UnboundedSender<Call>,
    deliveries: UnboundedReceiver<Delivery>,
    /// Vrai si le serveur a notifié depuis que la fenêtre l'a lu.
    changed: Arc<AtomicBool>,
    /// `None` si rien n'est à suivre sur ce serveur.
    pace: Option<Pace>,
}

impl Link {
    /// Dépose `call` dans la file ; il partira quand l'appel en vol aura
    /// répondu. Ne bloque jamais.
    pub fn send(&self, call: Call) {
        // Une file fermée est une tâche d'attache finie, et elle ne finit
        // qu'après avoir remis `Lost` : le modèle l'apprendra par sa file,
        // et un appel vers un serveur perdu n'a nulle part où aller.
        let _ = self.calls.send(call);
    }

    /// La plus ancienne réponse que la fenêtre n'a pas encore lue, puis la
    /// notification qui attend, en [`Delivery::Changed`]. Ne bloque jamais.
    pub fn try_recv(&mut self) -> Option<Delivery> {
        let delivery = self.deliveries.try_recv().ok();
        delivery.or_else(|| {
            let changed = self.changed.swap(false, Ordering::AcqRel);
            changed.then_some(Delivery::Changed)
        })
    }

    /// Le rythme auquel la fenêtre suit ce que le serveur lui notifie ;
    /// `None` si elle n'a rien à en suivre. Public pour le banc qui mène le
    /// modèle sans fenêtre (`cmd/svarog-mcp/tests/review/following.rs`).
    #[must_use]
    pub const fn pace(&self) -> Option<Pace> {
        self.pace
    }
}

/// Les termes de l'attache, que suit chaque appel du modèle.
pub(crate) struct Terms {
    /// Ce que chaque lecture et chaque écriture font du projet.
    pub tenure: Tenure,
    /// Ce que la fenêtre attend la réponse d'un appel, lecture ou écriture
    /// entière comprise, avant de tenir le serveur pour perdu ; une image
    /// et un import attendent plus (`patience.rs`).
    pub patience: Duration,
}

/// Attache la fenêtre au serveur au bout de `transport`, sur `runtime`,
/// aux `terms` de l'attache.
///
/// La première réponse est [`Delivery::Ready`] une fois `initialize`
/// passé, ou [`Delivery::Lost`] si le serveur ne l'a pas passé.
pub(crate) fn attach<T, E, A>(runtime: &Handle, transport: T, wake: impl Wake, terms: Terms) -> Link
where
    T: IntoTransport<RoleClient, E, A>,
    E: std::error::Error + Send + Sync + 'static,
    // Le marqueur d'adaptation de rmcp, qu'aucune valeur ne porte : la
    // tâche lancée en reste générique, donc le demande `'static`.
    A: 'static,
{
    let (link, queue) = queue(wake, terms.tenure.pace());
    runtime.spawn(task::run(transport, queue, terms));
    link
}

/// Les deux bouts d'une attache, qui suit le serveur à `pace` : celui que
/// la fenêtre tient, et celui de la tâche, qui tire les appels et remet les
/// réponses.
fn queue<W: Wake>(wake: W, pace: Option<Pace>) -> (Link, Queue<W>) {
    let (calls, queued) = mpsc::unbounded_channel();
    let (sender, deliveries) = mpsc::unbounded_channel();
    let changed = Arc::new(AtomicBool::new(false));
    let outbox = Arc::new(Outbox {
        sender,
        changed: Arc::clone(&changed),
        wake,
    });
    let link = Link {
        calls,
        deliveries,
        changed,
        pace,
    };
    (link, Queue { queued, outbox })
}

/// Le bout de l'attache que sa tâche tient.
struct Queue<W> {
    queued: UnboundedReceiver<Call>,
    outbox: Arc<Outbox<W>>,
}

impl<W> Queue<W> {
    /// Ce qui écoute le serveur pour la fenêtre.
    fn client(&self) -> ReviewClient<W> {
        ReviewClient {
            outbox: Arc::clone(&self.outbox),
        }
    }
}
