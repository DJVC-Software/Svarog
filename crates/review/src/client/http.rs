//! L'attache au serveur partagé de l'agent, en HTTP streamable (SV-240,
//! ADR 0016) : la fenêtre y est une session de plus, et le projet est celui
//! que le processus tient, qu'elle lit et écrit sans jamais le fermer
//! (`shared.rs`). Rien n'est lancé, et rien ne s'écrit sur le disque.
//!
//! **Le client reqwest est construit ici, jamais par rmcp**, pour deux
//! pièges que la sonde de conception de SV-240, restée hors du dépôt, a
//! relevés sous Windows 11 :
//!
//! - Un client construit sans pile TLS panique, « No rustls crypto provider
//!   is configured », dès que reqwest porte `rustls-no-provider` : c'est le
//!   cas dans l'arbre des épreuves de `svarog-mcp-server`, où
//!   `svarog-speech` unifie la feature, et
//!   `StreamableHttpClientTransport::from_uri` y paniquait de même. La pile
//!   est donc toujours passée : `ring`, et aucune racine, puisque rien ne
//!   part en https ([`ServerUrl`]). Les épreuves partagées de
//!   `svarog-mcp-server` (`tests/review/shared_*.rs`) attachent la fenêtre
//!   dans cet arbre-là.
//! - Le client par défaut lit `HTTP_PROXY` : posée sur le poste, la
//!   variable détournait jusqu'à une requête vers `127.0.0.1`, qui
//!   échouait au bout d'environ 2 s selon la sonde ; aucune épreuve ne le
//!   rejoue.
//!
//! Comme le client par défaut de rmcp : aucune redirection suivie — le
//! serveur n'en rend pas, et la suivre porterait la session à une adresse
//! que personne n'a donnée —, et aucune connexion de requête gardée d'un
//! appel à l'autre, que rmcp coupe pour un blocage d'environ 40 ms sous
//! Linux, non mesuré ici.
//!
//! **Un flux reste pourtant ouvert tant que la session vit.** Lu dans la
//! source de rmcp 3.3.0, rien exécuté : dès qu'une session existe, le
//! transport ouvre en `GET` le flux SSE où le serveur pousse ce qui ne
//! répond à aucune requête (`spawn_common_stream`,
//! `transport/streamable_http_client.rs`), et `svarog-mcp`, parti de la
//! configuration par défaut du service, le sert. C'est sur lui que le
//! serveur notifie à la fenêtre ce qu'une autre session a écrit (SV-276,
//! ADR 0017). Il ne prend pas le `Mutex` du projet. Tenu ouvert, il ne
//! garde pas la session en vie : le délai de 300 s ne repart que sur un
//! événement de la session, une requête ou un message du serveur, une
//! notification comprise (`session/local.rs`). Une fois la session
//! expirée, le transport le relance sur l'ancien identifiant, que le
//! serveur refuse, à intervalles croissants et sans limite d'essais
//! (`ExponentialBackoff::default()`). Son prix : l'une des 64 connexions
//! que le serveur sert à la fois (ADR 0016).
//!
//! **Une session fermée se refait seule, sans son abonnement.** Le serveur
//! ferme une session restée 300 s sans requête (ADR 0016) ; rmcp en refait
//! une à la requête suivante (`reinit_on_expired_session`), ce que la
//! sonde de SV-240 a vu après 330 s sans appel, le projet resté ouvert. La
//! session neuve n'est abonnée à rien : c'est le repli qui la réabonne
//! (`exchange.rs`). Le repli relisant au plus tard une minute après la
//! dernière nouvelle du serveur (`domain/follow.rs`), une fenêtre visible
//! ne reste plus 300 s sans requête. Une fenêtre réduite n'en fait aucune :
//! eframe n'appelle pas son interface, où vivent le suivi et le repli. Son
//! abonnement tombe au bail du serveur, sa session au délai d'inactivité,
//! et rouverte après plus d'une minute de silence, elle se réabonne en
//! relisant, avant toute autre relecture. Lu dans le code, et dans la
//! source d'eframe 0.36.2 (`glow_integration.rs`, une fenêtre invisible ne
//! passe que par `App::logic`) ; aucune épreuve n'attend 300 s ni ne réduit
//! une fenêtre.
//!
//! **Un serveur mort ne s'apprend qu'à l'appel suivant.** Sous une fenêtre
//! au repos, rien ne le dit ; l'appel suivant — un geste, « Relire », ou le
//! repli au plus tard une minute après la dernière nouvelle, lu dans le
//! code — échoue sur la connexion refusée, que `decode::failed` rend en
//! serveur perdu (`a_killed_shared_server_is_lost_at_the_next_call`,
//! `cmd/svarog-mcp/tests/review/shared_view.rs`). Un appel resté sans
//! réponse au-delà de la patience de l'attache est tenu pour perdu de
//! même (`client.rs`) : sur le serveur partagé, un outil de l'agent qui
//! tient le verrou du service plus longtemps, un long `media_import`, y
//! suffit, le serveur vivant ; et rien ne reprend un serveur perdu, la
//! fenêtre est à relancer (`domain/ask.rs`). Lu dans le code, non éprouvé.
//!
//! **Un refus de la porte se montre tel qu'elle l'écrit** (`door.rs`).

mod address;
mod door;
mod served;

use std::sync::Arc;
use std::time::Duration;

use reqwest::Client;
use reqwest::redirect::Policy;
use rmcp::serve_client;
use rmcp::transport::StreamableHttpClientTransport;
use rmcp::transport::streamable_http_client::StreamableHttpClientTransportConfig;
use svarog_platform::secret::SecretString;
use tokio::runtime::Handle;

use super::task::serve;
use super::{Link, Queue, Tenure, Terms, Wake, queue};
use crate::domain::ProjectPath;
use door::Door;

pub use address::{ServerUrl, UrlError};
pub use served::{ServeError, Served, ServedServer, attach_served};

/// Le serveur partagé que la fenêtre joint.
#[derive(Debug)]
pub struct HttpServer {
    /// Le point MCP du serveur.
    pub url: ServerUrl,
    /// Le jeton que la porte du serveur exige, s'il en exige un.
    pub token: Option<SecretString>,
    /// Le projet qu'une lecture ouvre si le processus n'en tient aucun.
    pub project: Option<ProjectPath>,
    /// Ce que la fenêtre attend la réponse d'un appel, lecture ou écriture
    /// entière comprise, avant de tenir le serveur pour perdu.
    pub patience: Duration,
}

/// Le client HTTP ne se construit pas.
#[derive(Debug, thiserror::Error)]
pub enum HttpError {
    /// rustls refuse la configuration.
    #[error("assembler la pile TLS du client HTTP : {0}")]
    Tls(rustls::Error),
    /// reqwest refuse le client.
    #[error("construire le client HTTP : {0}")]
    Client(reqwest::Error),
}

/// Attache la fenêtre au serveur partagé `server`, sur `runtime`.
///
/// La première réponse du [`Link`] est [`Delivery::Ready`] une fois
/// `initialize` passé ; [`Delivery::Denied`] si la porte du serveur refuse
/// le jeton ; [`Delivery::Lost`] pour tout autre échec.
///
/// [`Delivery::Ready`]: crate::Delivery::Ready
/// [`Delivery::Denied`]: crate::Delivery::Denied
/// [`Delivery::Lost`]: crate::Delivery::Lost
///
/// # Errors
///
/// [`HttpError`] si le client HTTP ne se construit pas. Un serveur
/// injoignable n'est pas une erreur ici, mais la première réponse.
pub fn attach_http(
    runtime: &Handle,
    server: HttpServer,
    wake: impl Wake,
) -> Result<Link, HttpError> {
    let HttpServer {
        url,
        token,
        project,
        patience,
    } = server;
    let client = client()?;
    let mut config =
        StreamableHttpClientTransportConfig::with_uri(url.as_str()).reinit_on_expired_session(true);
    if let Some(token) = &token {
        config = config.auth_header(token.expose_secret());
    }
    // Le transport lance sa tâche sur le runtime où il est créé.
    let _entered = runtime.enter();
    let transport = StreamableHttpClientTransport::with_client(client.clone(), config);
    let door = Door {
        client,
        url,
        token,
        patience,
    };
    let terms = Terms {
        tenure: Tenure::Shared(project),
        patience,
    };
    let (link, queue) = queue(wake, terms.tenure.pace());
    runtime.spawn(run(transport, queue, terms, door));
    Ok(link)
}

/// Sans mandataire, sans redirection, sans connexion gardée, et la pile
/// TLS passée : `ring`, aucune racine.
fn client() -> Result<Client, HttpError> {
    let crypto = Arc::new(rustls::crypto::ring::default_provider());
    let tls = rustls::ClientConfig::builder_with_provider(crypto)
        .with_safe_default_protocol_versions()
        .map_err(HttpError::Tls)?
        .with_root_certificates(rustls::RootCertStore::empty())
        .with_no_client_auth();
    Client::builder()
        .tls_backend_preconfigured(tls)
        .no_proxy()
        .redirect(Policy::none())
        .pool_max_idle_per_host(0)
        .build()
        .map_err(HttpError::Client)
}

/// La tâche de l'attache : `initialize`, puis la file des appels ; ou ce
/// que la porte a dit du jeton.
async fn run<W: Wake>(
    transport: StreamableHttpClientTransport<Client>,
    queue: Queue<W>,
    terms: Terms,
    door: Door,
) {
    match serve_client(queue.client(), transport).await {
        Ok(running) => serve(running, queue, &terms).await,
        Err(error) => queue.outbox.deliver(door.answer(&error).await),
    }
}
