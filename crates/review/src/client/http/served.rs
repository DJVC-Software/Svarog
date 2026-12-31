//! Le serveur que la fenêtre lance en HTTP quand une extension est active
//! (SV-407, ADR 0019) : son propre `svarog-mcp`, comme en attache enfant,
//! mais servi sur la boucle locale derrière un jeton, pour que ses
//! extensions y montent comme un agent.
//!
//! **Le port est choisi libre par la fenêtre**, qui le lie puis le rend
//! juste avant de lancer le serveur : `svarog-mcp` dit l'adresse qu'il lie
//! dans son journal, et la fenêtre ne le lit pas. Entre les deux, un autre
//! programme du poste peut prendre ce port ; le serveur s'arrête alors sur
//! sa liaison refusée, et la fenêtre le montre perdu.
//!
//! **Le jeton est tiré de l'OS** (32 octets) et passe au serveur par son
//! environnement, jamais par sa ligne de commande, que tout processus du
//! poste lit ; aux extensions, par l'objet `svarog` de chaque appel. La
//! porte l'exige de toute requête, boucle locale comprise (ADR 0016) : un
//! autre compte du poste ne monte pas dans le projet.
//!
//! **La fenêtre attend que le serveur écoute** avant `initialize`, sonde
//! après sonde, au plus sa patience ; un serveur sorti pendant ce temps est
//! perdu sans attendre la fin. L'enfant vit autant que la tâche de
//! l'attache, et meurt avec elle (`kill_on_drop`), comme en attache
//! enfant.

use std::fmt::Write as _;
use std::fs::File;
use std::io;
use std::net::{Ipv4Addr, SocketAddr, TcpListener};
use std::process::{Command, Stdio};
use std::time::{Duration, Instant};

use rmcp::transport::StreamableHttpClientTransport;
use rmcp::transport::streamable_http_client::StreamableHttpClientTransportConfig;
use svarog_platform::secret::SecretString;
use tokio::process::Child;
use tokio::runtime::Handle;

use super::door::Door;
use super::{HttpError, ServerUrl, client, run};
use crate::client::{Link, Queue, Tenure, Terms, Wake, queue};
use crate::domain::{Delivery, ProjectPath};
use crate::extension::Session;

/// La variable du jeton que `svarog-mcp` lit.
const TOKEN_VARIABLE: &str = "SVAROG_MCP_TOKEN";
/// Le pas entre deux sondes du port.
const BEAT: Duration = Duration::from_millis(20);

/// Le serveur que la fenêtre lance en HTTP.
#[derive(Debug)]
pub struct ServedServer {
    /// `svarog-mcp` et ses racines ; `--http`, le jeton et ses trois flux
    /// sont posés par l'attache.
    pub command: Command,
    /// Où la sortie d'erreur du serveur s'écrit.
    pub journal: File,
    /// Le projet que la fenêtre garde ouvert sur ce serveur.
    pub project: ProjectPath,
    /// Ce que la fenêtre attend le serveur, puis la réponse d'un appel.
    pub patience: Duration,
}

/// La fenêtre attachée à son serveur HTTP, et ce que ses extensions en
/// reçoivent.
#[derive(Debug)]
pub struct Served {
    /// Le client, que la fenêtre tient.
    pub link: Link,
    /// Le point du serveur, son jeton et le projet.
    pub session: Session,
}

/// Le serveur HTTP ne se lance pas.
#[derive(Debug, thiserror::Error)]
pub enum ServeError {
    /// Aucun port libre, ou le processus ne démarre pas.
    #[error("lancer le serveur en HTTP : {0}")]
    Io(#[from] io::Error),
    /// L'OS ne donne pas d'aléa pour le jeton.
    #[error("tirer le jeton du serveur : {0}")]
    Random(getrandom::Error),
    /// Le client HTTP ne se construit pas.
    #[error("{0}")]
    Http(#[from] HttpError),
}

/// Lance `server` en HTTP sur la boucle locale, derrière un jeton neuf, et
/// y attache la fenêtre, sur `runtime`.
///
/// # Errors
///
/// [`ServeError`] si rien n'a pu être lancé. Un serveur qui démarre puis
/// meurt n'est pas une erreur ici : c'est [`Delivery::Lost`], première
/// réponse du [`Link`].
pub fn attach_served(
    runtime: &Handle,
    server: ServedServer,
    wake: impl Wake,
) -> Result<Served, ServeError> {
    let ServedServer {
        command,
        journal,
        project,
        patience,
    } = server;
    let token = SecretString::new(token()?);
    let address = free()?;
    let _entered = runtime.enter();
    let child = spawned(command, journal, address, &token)?;
    let url = format!("http://{address}/mcp");
    let session = Session {
        server: url.clone(),
        token: Some(token.clone()),
        project: project.as_str().to_owned(),
    };
    let terms = Terms {
        tenure: Tenure::Served(project),
        patience,
    };
    let (link, queue) = queue(wake, terms.tenure.pace());
    let parsed = ServerUrl::parse(&url).map_err(|error| io::Error::other(error.to_string()))?;
    let door = Door {
        client: client()?,
        url: parsed,
        token: Some(token),
        patience,
    };
    runtime.spawn(attached(child, address, queue, (terms, door)));
    Ok(Served { link, session })
}

/// `command` lancé en HTTP à `address`, derrière `token`, sa sortie
/// d'erreur dans `journal`, tué quand on le lâche ; depuis le contexte
/// d'un runtime.
fn spawned(
    mut command: Command,
    journal: File,
    address: SocketAddr,
    token: &SecretString,
) -> io::Result<Child> {
    command
        .arg("--http")
        .arg(address.to_string())
        .env(TOKEN_VARIABLE, token.expose_secret())
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(journal);
    let mut command = tokio::process::Command::from(command);
    command.kill_on_drop(true);
    command.spawn()
}

/// La tâche de l'attache : le serveur attendu, puis servi comme le serveur
/// partagé ; l'enfant tué quand elle finit.
async fn attached<W: Wake>(
    mut child: Child,
    address: SocketAddr,
    queue: Queue<W>,
    (terms, door): (Terms, Door),
) {
    if !listening(&mut child, address, terms.patience).await {
        queue.outbox.deliver(Delivery::Lost);
        return;
    }
    let mut config = StreamableHttpClientTransportConfig::with_uri(door.url.as_str())
        .reinit_on_expired_session(true);
    if let Some(token) = &door.token {
        config = config.auth_header(token.expose_secret());
    }
    let transport = StreamableHttpClientTransport::with_client(door.client.clone(), config);
    run(transport, queue, terms, door).await;
    drop(child);
}

/// Vrai quand le serveur écoute à `address` ; faux s'il sort avant, ou
/// n'écoute pas dans `patience`.
async fn listening(child: &mut Child, address: SocketAddr, patience: Duration) -> bool {
    let deadline = Instant::now() + patience;
    while Instant::now() < deadline {
        if !matches!(child.try_wait(), Ok(None)) {
            return false;
        }
        if tokio::net::TcpStream::connect(address).await.is_ok() {
            return true;
        }
        tokio::time::sleep(BEAT).await;
    }
    false
}

/// Une adresse de la boucle locale dont le port est libre à cet instant.
fn free() -> io::Result<SocketAddr> {
    TcpListener::bind((Ipv4Addr::LOCALHOST, 0))?.local_addr()
}

/// Un jeton neuf : 32 octets de l'OS, en hexadécimal.
fn token() -> Result<String, ServeError> {
    let mut bytes = [0_u8; 32];
    getrandom::fill(&mut bytes).map_err(ServeError::Random)?;
    Ok(bytes
        .iter()
        .fold(String::with_capacity(64), |mut hex, byte| {
            // Écrire dans une `String` n'échoue pas.
            let _ = write!(hex, "{byte:02x}");
            hex
        }))
}
