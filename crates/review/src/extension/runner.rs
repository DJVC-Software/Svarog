//! La tâche d'une extension (ADR 0019) : la lancer, passer la poignée de
//! main, lire ses outils, puis porter les appels de la fenêtre un à un,
//! jusqu'à ce que la fenêtre ferme son projet.
//!
//! **Bornes.** Le lancement — poignée de main et `tools/list` — a
//! [`Bounds::start`] pour répondre ; un appel, [`Bounds::call`], dix
//! minutes ; un message, [`Bounds::reply`] octets (`bounded.rs`). Un appel
//! qui passe son délai, qu'on arrête, ou dont la réponse est trop grosse
//! fait tuer l'extension, puis la relance aussitôt : l'outil qui travaillait
//! encore n'a pas d'autre moyen d'être arrêté, et la suivante doit trouver
//! ses outils prêts.
//!
//! **Une extension qui meurt d'elle-même ne se relance pas seule** : une
//! extension cassée au lancement tournerait sans fin. Elle attend
//! [`Order::Restart`], que la fenêtre envoie sur un clic.
//!
//! **Un appel à la fois.** La fenêtre n'en envoie pas d'autre pendant
//! qu'un appel est en vol ; arrivé quand même, il est ignoré.

use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::Duration;

use rmcp::model::Tool;
use rmcp::serve_client;
use rmcp::service::{Peer, RoleClient, RunningService};
use rmcp::transport::async_rw::AsyncRwTransport;
use serde_json::{Map, Value};
use tokio::io::{AsyncRead, AsyncWrite};
use tokio::sync::mpsc::UnboundedReceiver;

use super::board::{Board, Drawn, Outcome, Status, ToolSpec};
use super::bounded::Bounded;
use super::call::{Asked, pump};
use super::declared::{self, Listening, Orders};
use super::start::{Pipe, Start};

/// Ce que la fenêtre demande à une extension.
#[derive(Debug)]
pub(crate) enum Order {
    /// Appelle cet outil avec ces arguments.
    Call(String, Map<String, Value>),
    /// Arrête l'appel en vol.
    Stop,
    /// Relance l'extension arrêtée.
    Restart,
}

/// Les bornes d'une extension.
#[derive(Clone, Copy, Debug)]
pub(crate) struct Bounds {
    /// Ce qu'ont la poignée de main et `tools/list` pour répondre.
    pub start: Duration,
    /// Ce qu'a un appel pour répondre.
    pub call: Duration,
    /// La plus longue ligne admise de l'extension, en octets.
    pub reply: usize,
}

/// Les bornes de l'ADR 0019 ; trente secondes pour le lancement, assez
/// pour qu'un interpréteur charge son SDK sur un poste chargé.
pub(crate) const BOUNDS: Bounds = Bounds {
    start: Duration::from_secs(30),
    call: Duration::from_secs(600),
    reply: 1024 * 1024,
};

/// Ce que la tâche fait ensuite.
pub(super) enum Next {
    /// Relancer l'extension.
    Respawn,
    /// Attendre que la fenêtre demande une relance.
    Wait,
    /// Finir : la fenêtre est partie.
    Quit,
}

/// Ce que la fenêtre fait de ce qu'une extension lui dit sans qu'elle le
/// demande : rien.
pub(crate) struct Quiet;

impl rmcp::ClientHandler for Quiet {}

/// Une extension lancée, sa poignée de main passée.
struct Session {
    running: RunningService<RoleClient, Quiet>,
    /// Lâché, le processus est tué.
    keep: Box<dyn std::any::Any + Send>,
    /// Levé si un message a passé la borne.
    over: Arc<AtomicBool>,
}

/// La tâche, jusqu'à ce que la fenêtre lâche l'autre bout de `orders`.
pub(crate) async fn run(
    mut start: impl Start,
    mut orders: UnboundedReceiver<Order>,
    board: Board,
    bounds: Bounds,
) {
    loop {
        // Une extension qui ne répond pas encore meurt aussi quand la
        // fenêtre la lâche (SV-511) : sans cela, désinstaller ou
        // Recharger la laisseraient vivre jusqu'au bout de `bounds.start`.
        let opened = tokio::select! {
            opened = open(&mut start, board.clone(), bounds) => opened,
            () = gone(&mut orders) => return,
        };
        let next = match opened {
            Ok(session) => serve(session, &mut orders, &board, bounds).await,
            Err(reason) => {
                board.write(|report| report.status = Status::Failed(reason));
                Next::Wait
            }
        };
        let again = match next {
            Next::Respawn => true,
            Next::Wait => restarted(&mut orders).await,
            Next::Quit => false,
        };
        if !again {
            return;
        }
    }
}

/// Rend la main quand la fenêtre est partie. Ce qu'elle demande avant
/// que l'extension soit prête se perd : elle n'appelle aucun outil
/// qu'elle n'a pas encore montré.
async fn gone(orders: &mut UnboundedReceiver<Order>) {
    while orders.recv().await.is_some() {}
}

/// Vrai quand la fenêtre demande une relance ; faux si elle est partie.
async fn restarted(orders: &mut UnboundedReceiver<Order>) -> bool {
    while let Some(order) = orders.recv().await {
        if matches!(order, Order::Restart) {
            return true;
        }
    }
    false
}

/// Lance l'extension, passe la poignée de main et lit ses outils ; ou dit
/// pourquoi elle ne sert pas.
async fn open<S: Start>(start: &mut S, board: Board, bounds: Bounds) -> Result<Session, String> {
    board.write(|report| report.status = Status::Starting);
    let Pipe { read, write, keep } = start.start().map_err(|error| format!("lancer : {error}"))?;
    let over = Arc::new(AtomicBool::new(false));
    let heard = declared::heard();
    // Sous la borne : la ligne gardée passe au plus d'une lecture les
    // 1 Mio, et la borne fait alors tomber le transport.
    let read = Bounded::new(
        Listening::new(read, Arc::clone(&heard)),
        bounds.reply,
        Arc::clone(&over),
    );
    let handshake = handshake(read, write);
    let opened = tokio::time::timeout(bounds.start, handshake).await;
    let opened = opened.map_err(|_| "aucune réponse au lancement".to_owned())?;
    let (running, tools) = opened.map_err(|reason| {
        if over.load(Ordering::Acquire) {
            "message de plus de 1 Mio".to_owned()
        } else {
            reason
        }
    })?;
    let mut orders = declared::take(&heard);
    board.write(|report| {
        report.status = Status::Ready;
        report.tools = tools
            .into_iter()
            .map(|tool| spec(tool, &mut orders))
            .collect();
        // Une demande de blocs perdue avec l'extension se refait.
        if report.drawn == Drawn::Asked {
            report.drawn = Drawn::Wanted;
        }
    });
    Ok(Session {
        running,
        keep,
        over,
    })
}

/// La poignée de main sur `read` et `write`, puis les outils.
pub(crate) async fn handshake<R, W>(
    read: Bounded<R>,
    write: W,
) -> Result<(RunningService<RoleClient, Quiet>, Vec<Tool>), String>
where
    R: AsyncRead + Send + Sync + Unpin + 'static,
    W: AsyncWrite + Send + Sync + Unpin + 'static,
{
    let running = serve_client(Quiet, AsyncRwTransport::new(read, write))
        .await
        .map_err(|error| format!("poignée de main : {error}"))?;
    let tools = tools(running.peer()).await?;
    Ok((running, tools))
}

/// Les outils que `peer` publie, toutes pages lues.
async fn tools(peer: &Peer<RoleClient>) -> Result<Vec<Tool>, String> {
    peer.list_all_tools()
        .await
        .map_err(|error| format!("tools/list : {error}"))
}

/// L'outil `tool`, tel que la fenêtre le montre ; l'ordre de ses
/// paramètres pris dans `orders`.
fn spec(tool: Tool, orders: &mut Orders) -> ToolSpec {
    ToolSpec {
        order: orders.remove(tool.name.as_ref()).unwrap_or_default(),
        title: tool.title.clone().unwrap_or_else(|| tool.name.to_string()),
        name: tool.name.into(),
        description: tool.description.map(String::from).unwrap_or_default(),
        schema: (*tool.input_schema).clone(),
    }
}

/// Les appels de la fenêtre, jusqu'à la mort de l'extension ou un appel
/// qui la fait tuer.
async fn serve(
    session: Session,
    orders: &mut UnboundedReceiver<Order>,
    board: &Board,
    bounds: Bounds,
) -> Next {
    let Session {
        running,
        keep: _keep,
        over,
    } = session;
    let peer = running.peer().clone();
    let asked = Asked {
        peer: &peer,
        bounds,
        over: &over,
    };
    tokio::select! {
        _ = running.waiting() => died(board, &over),
        next = pump(&asked, orders, board) => next,
    }
}

/// L'extension est morte hors de tout appel qu'on a vu finir.
fn died(board: &Board, over: &AtomicBool) -> Next {
    let too_large = over.load(Ordering::Acquire);
    board.write(|report| {
        if let Status::Calling(tool) = &report.status {
            let outcome = if too_large {
                Outcome::TooLarge
            } else {
                Outcome::Lost("l'extension s'est arrêtée".into())
            };
            report.last = Some((tool.clone(), outcome));
        }
        report.status = Status::Failed("l'extension s'est arrêtée".into());
    });
    if too_large { Next::Respawn } else { Next::Wait }
}
