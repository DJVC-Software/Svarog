//! L'exemple complet d'un connecteur (`examples/extensions/carnet`),
//! lancé pour de bon comme Diffusion le lance, contre un faux serveur
//! Carnet sur la boucle locale. Aucun vrai service, aucune vraie clé.
//!
//! **Sans Python ou sans le SDK MCP**, l'épreuve n'est pas jouée et le dit
//! sur stderr : l'exemple dépend d'un paquet que le dépôt n'installe pas.

use std::error::Error as StdError;
use std::io::{BufRead, BufReader, Read, Write};
use std::net::{TcpListener, TcpStream};
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::sync::{Arc, Mutex, PoisonError};
use std::thread;

use serde_json::{Value, json};
use svarog_platform::secret::SecretString;

use crate::buffer::Account;
use crate::connector::{Connector, Draft, Fault};
use crate::extension::{Outlets, scan};
use crate::publish::{Kind, Media, Request};

type TestResult = Result<(), Box<dyn StdError>>;

/// Ce que le faux serveur a reçu : la méthode, le chemin, l'en-tête
/// d'autorisation et le corps.
pub(crate) type Seen = Arc<Mutex<Vec<(String, String, String, String)>>>;

/// Le dossier des exemples, si l'exemple peut tourner ici.
#[expect(
    clippy::print_stderr,
    reason = "une épreuve non jouée se dit au lecteur du journal de test, qui n'a que stderr"
)]
pub(crate) fn examples() -> Option<PathBuf> {
    let probe = Command::new("python3")
        .args(["-c", "import mcp.server.mcpserver, mcp.types"])
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .status();
    if probe.is_ok_and(|status| status.success()) {
        return Some(Path::new(env!("CARGO_MANIFEST_DIR")).join("../../examples/extensions"));
    }
    eprintln!("carnet : python3 ou le SDK MCP 2 (`pip install --user mcp`) absent ; non joué");
    None
}

/// La réponse du faux Carnet à `method path`, pour le jeton `token`.
fn reply(method: &str, path: &str, token: &str) -> (u16, Value) {
    if token != "Bearer jeton-7" {
        return (401, json!({ "error": "jeton inconnu" }));
    }
    match (method, path.split('?').next().unwrap_or_default()) {
        ("GET", "/api/v1/me") => (200, json!({ "email": "ana@carnet.test" })),
        ("GET", "/api/v1/accounts") => (
            200,
            json!([{ "id": "7", "name": "Ana", "network": "mastodon", "handle": "@ana" }]),
        ),
        ("GET", "/api/v1/posts") => (
            200,
            json!([{ "id": "p1", "account": "7", "at": 1_700_000_100, "text": "Bonjour",
                     "media": "video", "views": 120, "likes": 9 }]),
        ),
        ("POST", "/api/v1/posts") => (201, json!({ "id": "p2" })),
        _ => (404, json!({})),
    }
}

/// Lit une requête de `stream`, la note dans `seen`, et y répond.
fn serve_one(stream: TcpStream, seen: &Seen) -> std::io::Result<()> {
    let mut reader = BufReader::new(stream.try_clone()?);
    let mut first = String::new();
    reader.read_line(&mut first)?;
    let mut words = first.split_whitespace();
    let (method, path) = (
        words.next().unwrap_or_default(),
        words.next().unwrap_or_default(),
    );
    let (mut token, mut length) = (String::new(), 0_usize);
    loop {
        let mut line = String::new();
        reader.read_line(&mut line)?;
        let line = line.trim_end();
        if line.is_empty() {
            break;
        }
        let (name, value) = line.split_once(':').unwrap_or_default();
        match name.to_ascii_lowercase().as_str() {
            "authorization" => token = value.trim().to_owned(),
            "content-length" => length = value.trim().parse().unwrap_or(0),
            _ => {}
        }
    }
    let mut body = vec![0; length];
    reader.read_exact(&mut body)?;
    let body = String::from_utf8_lossy(&body).into_owned();
    let (status, answer) = reply(method, path, &token);
    let lock = seen.lock();
    lock.unwrap_or_else(PoisonError::into_inner)
        .push((method.into(), path.into(), token, body));
    let answer = answer.to_string();
    let mut stream = stream;
    write!(
        stream,
        "HTTP/1.1 {status} X\r\nContent-Type: application/json\r\nContent-Length: {}\r\n\
         Connection: close\r\n\r\n{answer}",
        answer.len()
    )
}

/// Le faux Carnet, sur un port libre ; son adresse et ce qu'il reçoit.
pub(crate) fn fake_carnet() -> Result<(String, Seen), Box<dyn StdError>> {
    let listener = TcpListener::bind("127.0.0.1:0")?;
    let address = format!("http://{}", listener.local_addr()?);
    let seen: Seen = Arc::default();
    let noted = Arc::clone(&seen);
    thread::spawn(move || {
        for stream in listener.incoming().flatten() {
            // Une requête mal lue ne fait que manquer à l'épreuve, qui le
            // dira par ses assertions.
            let _ = serve_one(stream, &noted);
        }
    });
    Ok((address, seen))
}

/// LE CRITÈRE : l'exemple d'un connecteur relie Diffusion au service :
/// comptes, chiffres des posts et publication, le jeton dans l'en-tête
/// de chaque requête ; un jeton refusé se dit « clé refusée ».
///
/// Les mutations qu'il tue : un exemple qui n'enverrait pas le jeton, ou
/// l'enverrait ailleurs que dans l'en-tête ; des comptes sans le préfixe
/// qui les sépare d'un autre service ; un refus mal traduit.
#[test]
fn the_example_connector_talks_to_a_local_fake_service() -> TestResult {
    let Some(examples) = examples() else {
        return Ok(());
    };
    let (address, seen) = fake_carnet()?;
    let journals = std::env::temp_dir().join(format!("svarog-carnet-{}", std::process::id()));
    let outlets = carnet(&examples, &journals);
    let connector = outlets.connectors().next().ok_or("connecteur absent")?;
    let runtime = tokio::runtime::Builder::new_multi_thread()
        .worker_threads(2)
        .enable_all()
        .build()?;
    let key = SecretString::new(format!("jeton-7@{address}"));
    let (roster, posts, id) = runtime.block_on(async {
        let roster = connector.roster(&key).await?;
        let posts = connector.harvest(&key, &roster, 1_700_000_000).await?;
        let id = publish(&*connector, &key, &roster.accounts[0]).await?;
        Ok::<_, crate::connector::ConnectorError>((roster, posts, id))
    })?;
    assert_eq!(roster.owner.as_deref(), Some("ana@carnet.test"));
    assert_eq!(roster.accounts[0].id, "carnet:7");
    assert_eq!(posts[0].account, "carnet:7");
    assert!((posts[0].harvest.views - 120.0).abs() < f64::EPSILON);
    assert_eq!(id, "p2");
    let wrong = SecretString::new(format!("autre@{address}"));
    let refused = runtime.block_on(connector.roster(&wrong));
    assert_eq!(
        refused.err().map(|error| error.fault),
        Some(Fault::KeyRefused)
    );
    // Le journal de l'extension n'a plus rien à dire ; absent, rien à retirer.
    let _ = std::fs::remove_dir_all(&journals);
    heard(&seen)
}

/// Le connecteur de l'exemple Carnet, trouvé dans `examples`, son journal
/// sous `journals`.
fn carnet(examples: &Path, journals: &Path) -> Outlets {
    let found: Vec<_> = scan(examples)
        .into_iter()
        .filter(|found| found.folder == "carnet")
        .collect();
    Outlets::new(&found, journals)
}

/// Ce que le faux Carnet a reçu : le post dans sa forme, et le jeton dans
/// l'en-tête de chaque requête sauf celle du jeton refusé.
fn heard(seen: &Seen) -> TestResult {
    let seen = seen.lock().unwrap_or_else(PoisonError::into_inner).clone();
    let post = seen
        .iter()
        .find(|(method, ..)| method == "POST")
        .ok_or("aucun POST")?;
    let body: Value = serde_json::from_str(&post.3)?;
    assert_eq!(body["account"], "7");
    assert_eq!(body["media"], json!(["https://site.test/a.mp4"]));
    let authorized = seen
        .iter()
        .filter(|(_, _, token, _)| token == "Bearer jeton-7");
    assert_eq!(authorized.count(), seen.len() - 1, "{seen:?}");
    Ok(())
}

/// Publie « Bonjour » sur `account`, une vidéo jointe.
async fn publish(
    connector: &dyn Connector,
    key: &SecretString,
    account: &Account,
) -> Result<String, crate::connector::ConnectorError> {
    let request = Request {
        channels: vec![account.id.clone()],
        caption: "Bonjour".into(),
        kind: Kind::Post,
        ..Request::default()
    };
    let assets = [(Media::Video, "https://site.test/a.mp4".to_owned())];
    let draft = Draft {
        account,
        request: &request,
        assets: &assets,
    };
    connector.publish(key, draft).await
}
