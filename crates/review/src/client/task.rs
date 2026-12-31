//! La tâche de l'attache : la poignée de main `initialize`, puis la file
//! des appels, jusqu'à la fin du serveur ou de la fenêtre.
//!
//! **La mort de l'enfant s'apprend sans appel en vol.** La tâche attend à
//! la fois la fin du service rmcp et la fin de la file ; la première qui
//! arrive décide. Un serveur parti rend [`Delivery::Lost`] ; une fenêtre
//! partie ferme le service, donc l'entrée du serveur. En HTTP, rmcp ne voit
//! pas mourir le serveur entre deux requêtes : la perte ne s'apprend qu'à
//! l'appel suivant (`http.rs`).
//!
//! **Un serveur qui ne répond plus est perdu, lui aussi.** Un appel du
//! modèle — une lecture ou une écriture entière comprise — qui n'a pas sa
//! réponse dans le délai de l'attache, plus long pour une image et pour
//! l'import d'un dépôt (`patience.rs`), rend [`Delivery::Lost`], et la file
//! s'arrête : comme pour une fenêtre partie, le service est fermé, et rmcp
//! ferme l'entrée de l'enfant, puis le tue s'il n'est pas sorti trois
//! secondes plus tard (`graceful_shutdown`, `transport/child_process.rs`
//! de rmcp 3.3.0). Sans ce délai, un enfant qui cesserait de répondre sans mourir,
//! le projet ouvert, en garderait le verrou, et le `project_open` de
//! l'agent serait refusé jusqu'à la fermeture de la fenêtre.

use rmcp::service::{RoleClient, RunningService};
use rmcp::transport::IntoTransport;
use rmcp::{Peer, serve_client};
use tokio::sync::mpsc::UnboundedReceiver;

use super::outbox::{Outbox, ReviewClient};
use super::{Queue, Terms, Wake, exchange, patience};
use crate::domain::{Call, Delivery};

/// La tâche de l'attache, de la poignée de main à la fin du serveur ou de
/// la fenêtre.
pub(super) async fn run<T, E, A, W>(transport: T, queue: Queue<W>, terms: Terms)
where
    T: IntoTransport<RoleClient, E, A>,
    E: std::error::Error + Send + Sync + 'static,
    W: Wake,
{
    match serve_client(queue.client(), transport).await {
        Ok(running) => serve(running, queue, &terms).await,
        // Un serveur qui ne passe pas `initialize` n'a jamais été là pour
        // la fenêtre : processus mort au lancement, ou qui ne parle pas
        // MCP. La cause n'a nulle part où s'écrire, la fenêtre ne tenant
        // aucun journal ; celle du serveur est dans le sien.
        Err(_) => queue.outbox.deliver(Delivery::Lost),
    }
}

/// Le serveur a passé `initialize` : la file des appels, jusqu'à la fin du
/// serveur ou de la fenêtre.
pub(super) async fn serve<W: Wake>(
    running: RunningService<RoleClient, ReviewClient<W>>,
    queue: Queue<W>,
    terms: &Terms,
) {
    let Queue { queued, outbox } = queue;
    outbox.deliver(Delivery::Ready);
    let peer = running.peer().clone();
    tokio::select! {
        // Fermé, annulé ou tâche morte : pour la fenêtre, c'est un serveur
        // qui n'est plus là, quelle qu'en soit la raison.
        _ = running.waiting() => outbox.deliver(Delivery::Lost),
        // La fenêtre est partie, ou le serveur ne répond plus. Quitter
        // cette branche lâche `running`, dont la garde annule le service :
        // rmcp ferme alors l'entrée du serveur, que `svarog-mcp` lit comme
        // la fin de la session. Un enfant figé, qui ne la lit plus, n'est
        // tué par rmcp que trois secondes plus tard, dans une tâche que
        // l'arrêt du runtime abandonne si la fenêtre est partie : c'est
        // alors `kill_on_drop` qui le tue (`child.rs`). En HTTP, seule la
        // session de la fenêtre finit : aucun outil n'est appelé, et le
        // projet du processus reste ouvert pour l'agent.
        () = pump(&peer, queued, &outbox, terms) => {}
    }
}

/// La file : un appel, sa réponse remise, puis l'appel suivant ; jusqu'à
/// la fin de la file, ou au premier appel resté sans réponse au bout de ce
/// que la patience des `terms` lui accorde.
async fn pump(
    peer: &Peer<RoleClient>,
    mut queued: UnboundedReceiver<Call>,
    outbox: &Outbox<impl Wake>,
    terms: &Terms,
) {
    while let Some(call) = queued.recv().await {
        let patience = patience::of(&call, terms.patience);
        let exchanged = exchange::exchange(peer, &terms.tenure, call);
        let answered = tokio::time::timeout(patience, exchanged).await;
        let Ok(delivery) = answered else {
            outbox.deliver(Delivery::Lost);
            return;
        };
        outbox.deliver(delivery);
    }
}
