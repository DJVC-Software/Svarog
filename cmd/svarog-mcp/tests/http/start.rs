//! Ce que le démarrage refuse, mesuré sur le binaire : une adresse hors de
//! la boucle locale sans jeton, une adresse qui est un nom, un port déjà
//! pris.
//!
//! **Chaque lancement est borné et sondé de son vivant.** Un binaire qui
//! passerait outre la porte servirait sans fin : attendre sa sortie sans
//! délai suspendrait l'épreuve au lieu de la faire tomber. Et un port se
//! sonde pendant que le processus vit : une fois sorti, il a rendu tout ce
//! qu'il avait lié, et la sonde ne verrait plus rien.

use std::io::Read;
use std::net::{SocketAddr, TcpListener, TcpStream};
use std::path::Path;
use std::process::{Command, Stdio};
use std::thread;
use std::time::{Duration, Instant};

use crate::served::site;
use crate::{Outcome, TIMEOUT, TestResult};

/// Ce qu'une sonde attend d'un port : sur la boucle locale, un port qui
/// écoute répond en moins d'une milliseconde.
const PROBE: Duration = Duration::from_millis(50);

/// Le pas entre deux sondes, pour ne pas tourner à vide là où le refus
/// d'un port fermé est immédiat.
const BEAT: Duration = Duration::from_millis(10);

/// Ce que le binaire a laissé en sortant.
struct Ended {
    code: Option<i32>,
    stderr: String,
}

/// Un port que l'OS vient de rendre libre sur la boucle locale.
fn free_port() -> Outcome<u16> {
    Ok(TcpListener::bind("127.0.0.1:0")?.local_addr()?.port())
}

/// Le binaire en `--http address`, sous `root` et sans jeton, mené à sa
/// sortie en [`TIMEOUT`] au plus ; tant qu'il vit, `probe` ne doit
/// répondre à aucune connexion.
///
/// Un serveur qui vit au-delà du délai, ou à qui la sonde parvient, est
/// tué : l'épreuve tombe au lieu de pendre.
fn ended(address: &str, root: &Path, probe: Option<SocketAddr>) -> Outcome<Ended> {
    let mut child = Command::new(env!("CARGO_BIN_EXE_svarog-mcp"))
        .args(["--http", address, "--root", &root.to_string_lossy()])
        .env_remove("SVAROG_MCP_TOKEN")
        .env("SVAROG_CACHE_DIR", root.join("cache"))
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::piped())
        .spawn()?;
    let mut stderr = child.stderr.take().ok_or("stderr du binaire absent")?;
    let said = thread::spawn(move || {
        let mut text = String::new();
        stderr.read_to_string(&mut text).map(|_| text)
    });
    let deadline = Instant::now() + TIMEOUT;
    let status = loop {
        if let Some(status) = child.try_wait()? {
            break status;
        }
        let reached = probe.is_some_and(|port| TcpStream::connect_timeout(&port, PROBE).is_ok());
        if reached || Instant::now() > deadline {
            child.kill()?;
            child.wait()?;
            let why = if reached { "écoute" } else { "vit encore" };
            return Err(format!("{address} : le binaire {why} ; tué").into());
        }
        thread::sleep(BEAT);
    };
    let stderr = said.join().map_err(|_| "fil de stderr")??;
    Ok(Ended {
        code: status.code(),
        stderr,
    })
}

/// Le critère : hors de la boucle locale, sans jeton, le serveur refuse
/// de démarrer, sur le code 2, avant d'avoir rien lié.
///
/// `192.0.2.1` (RFC 5737) n'est l'adresse d'aucun poste : une liaison
/// tentée avant la porte y échouerait, sur le code 1 et un autre message.
/// `0.0.0.0` est l'adresse que l'opérateur écrira : rien n'y écoute tant
/// que le binaire vit — une liaison faite avant la porte, et tenue même un
/// instant, répondrait à la sonde de la boucle locale.
#[test]
fn a_non_loopback_address_without_a_token_is_refused_before_anything_listens() -> TestResult {
    let root = site("hors-boucle")?;
    let port = free_port()?;
    let probe = SocketAddr::from(([127, 0, 0, 1], port));
    for address in [format!("192.0.2.1:{port}"), format!("0.0.0.0:{port}")] {
        let ended = ended(&address, &root, Some(probe))?;
        let stderr = &ended.stderr;
        assert_eq!(ended.code, Some(2), "{address} : {stderr}");
        assert!(stderr.contains("SVAROG_MCP_TOKEN"), "{address} : {stderr}");
        assert!(stderr.contains(&address), "{address} : {stderr}");
        assert!(!stderr.contains("démarré"), "{address} : {stderr}");
    }
    Ok(())
}

/// Une adresse qui n'est pas une IP et un port s'arrête sur le code 2,
/// comme tout argument refusé.
#[test]
fn an_http_address_that_is_a_name_stops_the_start() -> TestResult {
    let root = site("nom")?;
    let ended = ended("localhost:7777", &root, None)?;
    assert_eq!(ended.code, Some(2), "{}", ended.stderr);
    assert!(
        ended.stderr.contains("--http localhost:7777"),
        "{}",
        ended.stderr
    );
    Ok(())
}

/// Un port déjà pris — l'échec le plus probable d'un `--http
/// 127.0.0.1:7777` — arrête le démarrage sur le code 1, en nommant
/// l'adresse : ce n'est pas une ligne de commande fausse, mais un poste
/// qui ne la sert pas.
#[test]
fn a_port_already_taken_stops_the_start_on_code_1() -> TestResult {
    let root = site("port-pris")?;
    let taken = TcpListener::bind("127.0.0.1:0")?;
    let address = taken.local_addr()?.to_string();
    let ended = ended(&address, &root, None)?;
    let stderr = &ended.stderr;
    assert_eq!(ended.code, Some(1), "{stderr}");
    assert!(stderr.contains(&format!("lier {address}")), "{stderr}");
    assert!(!stderr.contains("démarré"), "{stderr}");
    drop(taken);
    Ok(())
}
