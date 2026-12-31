//! Le transport HTTP streamable (SV-166) : une session par client, un
//! projet par processus, partagé par toutes les sessions (SV-275).
//!
//! `rmcp` ne fournit qu'un service et sa fonction `handle` ; l'écoute est
//! ici, sur hyper nu, et chaque requête passe la porte (`guard.rs`) avant
//! d'atteindre le service.
//!
//! **La fabrique de session rend le serveur d'une session neuve
//! (`SvarogServer::session`), jamais un service neuf.** `SvarogServer` ne
//! porte que des `Arc` — le projet derrière son `Mutex`, la file de rendu,
//! le moteur de synthèse, les racines — et chaque session les partage. Lu
//! dans la source de `rmcp` 3.3.0, la fabrique est appelée à chaque
//! `initialize` d'une session, mais aussi à chaque requête du protocole
//! 2026-07-28, qui n'a plus de session : une fabrique qui reconstruirait le
//! service donnerait un projet par requête, et ni l'agent ni la fenêtre ne
//! verraient jamais ce que l'autre a monté. Ce qui est propre à une
//! session — le pair, l'annulation, le jeton de progression — vit chez
//! `rmcp`, dans le contexte de chaque requête ; sa place dans le registre
//! des abonnés (SV-276), dans son serveur.
//!
//! **Un `clone` ne suffit pas** : il garde la place de celui dont il
//! vient, et toutes les sessions n'en feraient qu'une pour le registre.
//! L'écriture de l'une, tenue pour celle de l'émettrice, ne serait dite à
//! aucune autre (ADR 0017). Une requête du protocole 2026-07-28 reçoit
//! ainsi une place qui tombe avec elle : elle ne peut pas s'abonner,
//! `rmcp` ne servant `resources/subscribe` qu'aux sessions, et ce qu'elle
//! écrit est dit à chaque abonné.
//!
//! **Ctrl-C arrête le serveur, et l'arrêt défait ce qui tourne.** Le
//! ffmpeg d'un rendu a son propre groupe de processus
//! (`platform::process`) : le Ctrl-C du terminal ne l'atteint pas, et
//! seule la chute de la tâche qui le suit le tue (`kill_on_drop`) et
//! efface son dossier de travail. Un processus tué ne lance aucun
//! destructeur : sans gestionnaire, Ctrl-C laissait ffmpeg encoder seul.
//! Rendre la main à `main` fait tomber l'exécuteur, ses tâches et le
//! dernier clone du serveur. Un arrêt par `kill` — `SIGTERM`, `SIGKILL`,
//! `TerminateProcess` — n'a pas cette issue. L'attente du signal est seule
//! hors de portée d'une épreuve : envoyer un `CTRL_C_EVENT` à un autre
//! processus passe par `unsafe`, que le dépôt interdit
//! (`crates/cli/src/render/tests.rs`).
//!
//! **Une connexion se borne.** Les en-têtes d'une requête doivent arriver
//! en [`HEADER_READ_TIMEOUT`] — y compris ceux de la requête suivante d'une
//! connexion gardée ouverte —, et au plus [`MAX_CONNECTIONS`] connexions
//! sont servies à la fois : la porte ne juge le jeton qu'une fois les
//! en-têtes lus, et sans ces deux bornes un pair sans jeton tiendrait des
//! connexions muettes sans fin, chacune avec son tampon d'en-têtes.

use std::convert::Infallible;
use std::future::Future;
use std::io;
use std::net::SocketAddr;
use std::pin::pin;
use std::sync::Arc;
use std::time::Duration;

use hyper::body::Incoming;
use hyper::server::conn::http1;
use hyper::service::service_fn;
use hyper::{Request, Response};
use hyper_util::rt::{TokioIo, TokioTimer};
use rmcp::transport::streamable_http_server::StreamableHttpService;
use rmcp::transport::streamable_http_server::session::local::LocalSessionManager;
use svarog_mcp::{Roots, SvarogServer};
use tokio::net::{TcpListener, TcpStream};
use tokio::sync::{OwnedSemaphorePermit, Semaphore};

use self::guard::{Body, ENDPOINT};
pub use self::guard::{Gate, TokenRequired};

mod guard;

/// Le temps laissé à un client pour envoyer les en-têtes d'une requête.
///
/// Un client les écrit d'un bloc ; dix secondes laissent un poste chargé
/// le faire. Le délai court aussi entre deux requêtes d'une connexion
/// gardée ouverte, qu'il ferme au bout du même temps : le client en ouvre
/// une autre. Un flux SSE en cours n'est pas une attente d'en-têtes, et
/// n'est pas coupé.
const HEADER_READ_TIMEOUT: Duration = Duration::from_secs(10);

/// Combien de connexions sont servies à la fois ; la suivante attend dans
/// la file de l'OS qu'une se ferme.
///
/// Deux clients en tiennent quelques-unes chacun — un flux SSE ouvert et
/// les `POST` de ses appels. Soixante-quatre bornent les tampons
/// d'en-têtes de hyper (408 Kio chacun au plus) à 25,5 Mio.
const MAX_CONNECTIONS: usize = 64;

/// Ce qui arrête le transport.
#[derive(Debug, thiserror::Error)]
pub enum Error {
    /// L'adresse ne se lie pas : déjà prise, ou pas une adresse du poste.
    #[error("lier {addr} : {source}")]
    Bind {
        /// L'adresse demandée.
        addr: SocketAddr,
        /// Ce que l'OS a répondu.
        source: io::Error,
    },
}

/// La porte et le service derrière elle, partagés par toutes les
/// connexions.
struct Door {
    gate: Gate,
    service: StreamableHttpService<SvarogServer, LocalSessionManager>,
}

/// Sert `server` sur `addr` derrière `gate`, jusqu'au premier Ctrl-C.
/// `roots` n'est lu que pour le journal.
///
/// # Errors
///
/// [`Error::Bind`] si l'adresse ne se lie pas.
pub async fn serve(
    server: SvarogServer,
    addr: SocketAddr,
    gate: Gate,
    roots: &Roots,
) -> Result<(), Error> {
    let bound_error = |source| Error::Bind { addr, source };
    let listener = TcpListener::bind(addr).await.map_err(bound_error)?;
    let bound = listener.local_addr().map_err(bound_error)?;
    let service = StreamableHttpService::new(
        move || Ok(server.session()),
        Arc::new(LocalSessionManager::default()),
        gate.config(bound),
    );
    // L'adresse liée, et non l'adresse demandée : avec le port 0, c'est la
    // seule façon pour un client de la connaître. Sur stderr, et le jeton
    // n'y est jamais — seulement s'il est exigé.
    tracing::info!(
        transport = "http",
        address = %bound,
        endpoint = ENDPOINT,
        token = gate.requires_token(),
        roots = ?roots.declared(),
        scratch = ?roots.scratch(),
        "serveur MCP démarré"
    );
    let door = Arc::new(Door { gate, service });
    accepted_until(&listener, &door, interrupted()).await;
    tracing::info!(
        transport = "http",
        "interruption reçue : serveur MCP arrêté"
    );
    Ok(())
}

/// Le premier Ctrl-C ; jamais, si le gestionnaire ne se pose pas.
async fn interrupted() {
    if let Err(error) = tokio::signal::ctrl_c().await {
        // Rendre la main arrêterait aussitôt un serveur que personne n'a
        // interrompu.
        tracing::warn!(%error, "Ctrl-C ne s'écoute pas : le serveur ne s'arrêtera que tué");
        std::future::pending::<()>().await;
    }
}

/// Les connexions de `listener`, chacune sur sa tâche, jusqu'à `stop`.
///
/// La place se prend avant l'acceptation : une connexion de trop reste
/// dans la file de l'OS au lieu d'être acceptée puis tenue sans être lue.
async fn accepted_until(listener: &TcpListener, door: &Arc<Door>, stop: impl Future<Output = ()>) {
    let places = Arc::new(Semaphore::new(MAX_CONNECTIONS));
    let mut stop = pin!(stop);
    loop {
        let next = async {
            let place = Arc::clone(&places).acquire_owned().await;
            (place, listener.accept().await)
        };
        let (place, accepted) = tokio::select! {
            () = &mut stop => return,
            next = next => next,
        };
        // Un sémaphore ne refuse qu'une fois fermé, et rien ne ferme
        // celui-ci.
        let Ok(place) = place else { return };
        match accepted {
            Ok((stream, _)) => {
                // Sans TCP_NODELAY, Nagle retient le second petit envoi d'une
                // réponse (le corps après les en-têtes, l'événement après
                // l'ouverture du flux) jusqu'à l'accusé du premier, que le
                // client retarde : 40 ms par appel sur une connexion gardée
                // (SV-386). Refusé, il ne coûte que ce délai : la connexion
                // est servie quand même.
                if let Err(error) = stream.set_nodelay(true) {
                    tracing::debug!(%error, "TCP_NODELAY refusé");
                }
                tokio::spawn(connection(Arc::clone(door), stream, place));
            }
            // Un client parti avant d'être accepté ne doit pas arrêter le
            // serveur des autres.
            Err(error) => tracing::warn!(%error, "connexion HTTP perdue à l'acceptation"),
        }
    }
}

/// Une connexion HTTP/1, servie jusqu'à sa fermeture ; sa place se rend
/// avec elle.
async fn connection(door: Arc<Door>, stream: TcpStream, place: OwnedSemaphorePermit) {
    let handler = service_fn(move |request| {
        let door = Arc::clone(&door);
        async move { Ok::<_, Infallible>(door.answer(request).await) }
    });
    // Sans minuteur, hyper ne tient pas son délai d'en-têtes par défaut
    // (30 s) : il le désactive.
    let served = http1::Builder::new()
        .timer(TokioTimer::new())
        .header_read_timeout(HEADER_READ_TIMEOUT)
        .serve_connection(TokioIo::new(stream), handler)
        .await;
    if let Err(error) = served {
        // Un client qui coupe au milieu d'un flux en est la cause courante,
        // un client muet au-delà du délai l'autre.
        tracing::debug!(%error, "connexion HTTP close en erreur");
    }
    drop(place);
}

impl Door {
    async fn answer(&self, mut request: Request<Incoming>) -> Response<Body> {
        if let Err(refusal) = self.gate.admit(&mut request) {
            return refusal.response();
        }
        self.service.handle(request).await
    }
}
