//! Le squelette d'une extension (SV-498) contre la vraie fenêtre :
//! `svarog-mcp extension new` l'écrit, son épreuve passe, la fenêtre le
//! lance et l'appelle ; son code changé, Recharger le relance avec son
//! nouvel outil, sans relancer la fenêtre.
//!
//! **Sans Python ou sans le SDK MCP**, l'épreuve n'est pas jouée et le dit
//! sur stderr, comme celle de l'exemple (`example.rs`).

use std::error::Error as StdError;
use std::fs;
use std::path::Path;
use std::process::{Command, Stdio};
use std::sync::Arc;
use std::time::{Duration, Instant};

use serde_json::Map;
use svarog_review::{Bench, Here, Outcome, Request, Session, Standing, Status, Wake, scan};

use super::{Bounded, PATIENCE, Site, TestResult};

/// Personne à réveiller : l'épreuve relit le tableau en boucle.
struct Asleep;

impl Wake for Asleep {
    fn wake(&self) {}
}

/// Vrai si le squelette Python peut tourner ici.
#[expect(
    clippy::print_stderr,
    reason = "une épreuve non jouée se dit au lecteur du journal de test, qui n'a que stderr"
)]
fn python(test: &str) -> bool {
    let probe = Command::new("python3")
        .args(["-c", "import mcp.server.mcpserver, mcp.client.client"])
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .status();
    let ready = probe.is_ok_and(|status| status.success());
    if !ready {
        eprintln!("{test} : python3 ou le SDK MCP 2 (`pip install --user mcp`) absent ; non joué");
    }
    ready
}

/// Le squelette `essai`, écrit sous `parent` par le binaire.
fn scaffolded(parent: &Path) -> TestResult {
    let output = Command::new(env!("CARGO_BIN_EXE_svarog-mcp"))
        .args(["extension", "new", "essai", "--python", "--dir"])
        .arg(parent)
        .stdin(Stdio::null())
        .output()?;
    let said = String::from_utf8_lossy(&output.stdout);
    assert!(
        output.status.success(),
        "{said}{}",
        String::from_utf8_lossy(&output.stderr)
    );
    assert!(said.contains("essai"), "{said}");
    Ok(())
}

/// Le tableau de l'extension de `bench`, une fois que `ready` le dit.
fn until(bench: &Bench, ready: impl Fn(&Standing) -> bool) -> Result<Standing, Box<dyn StdError>> {
    let deadline = Instant::now() + 4 * PATIENCE;
    loop {
        let standing = bench.reports().remove(0).1;
        if ready(&standing) {
            return Ok(standing);
        }
        if Instant::now() > deadline {
            return Err(format!("attendu en vain ; tableau : {standing:?}").into());
        }
        std::thread::sleep(Duration::from_millis(20));
    }
}

/// Le texte de l'outil `hello`, appelé à la tête de lecture 5/2.
fn hello(bench: &Bench) -> Result<String, Box<dyn StdError>> {
    let request = Request {
        tool: "hello".into(),
        arguments: Map::new(),
    };
    let here = Here {
        playhead: "5/2".into(),
        selection: vec!["clip-1".into()],
    };
    bench.call(0, request, &here);
    let standing = until(bench, |standing| standing.last.is_some())?;
    match standing.last {
        Some((_, Outcome::Answered { text, error: false })) => Ok(text),
        other => Err(format!("réponse inattendue : {other:?}").into()),
    }
}

/// L'épreuve du squelette de `dir`, jouée comme son README la donne.
fn unittest(dir: &Path) -> TestResult {
    let tested = Command::new("python3")
        .args(["-m", "unittest"])
        .current_dir(dir)
        .stdin(Stdio::null())
        .output()?;
    let said = String::from_utf8_lossy(&tested.stderr);
    assert!(tested.status.success(), "{said}");
    Ok(())
}

/// Les extensions de `parent` lancées sur `runtime`, sans serveur où monter.
fn started(runtime: &Bounded, parent: &Path, journals: &Path) -> Result<Bench, Box<dyn StdError>> {
    let session = Session {
        server: String::new(),
        token: None,
        project: String::new(),
    };
    let wake: Arc<dyn Wake> = Arc::new(Asleep);
    let handle = runtime.runtime()?.handle();
    Ok(Bench::start(
        handle,
        scan(parent),
        journals,
        (session, wake),
    ))
}

/// LE CRITÈRE : `svarog-mcp extension new` crée un squelette qui marche,
/// et une extension modifiée se recharge sans relancer la fenêtre.
///
/// Les mutations qu'il tue : un squelette dont l'épreuve échoue, ou que la
/// fenêtre ne lance pas ; un outil qui ne lit pas l'objet `svarog` ; un
/// Recharger qui garderait l'ancien processus, et l'ancien titre.
#[test]
fn a_scaffolded_extension_runs_and_reloads_with_its_changed_code() -> TestResult {
    if !python("a_scaffolded_extension_runs_and_reloads") {
        return Ok(());
    }
    let site = Site::new("kit-python")?;
    let parent = site.dir.join("extensions");
    scaffolded(&parent)?;
    let dir = parent.join("essai");
    unittest(&dir)?;

    let runtime = Bounded::new()?;
    let mut bench = started(&runtime, &parent, &site.dir.join("journaux"))?;
    let standing = until(&bench, |standing| standing.status == Status::Ready)?;
    assert_eq!(standing.tools[0].title, "Dire bonjour");
    let answer = hello(&bench)?;
    assert!(
        answer.contains("5/2") && answer.contains("1 clip(s)"),
        "{answer}"
    );

    let main = dir.join("main.py");
    fs::write(
        &main,
        fs::read_to_string(&main)?.replace("Dire bonjour", "Saluer"),
    )?;
    bench.reload(scan(&parent));
    let standing = until(&bench, |standing| {
        standing.status == Status::Ready && standing.tools.iter().any(|tool| tool.title == "Saluer")
    })?;
    assert_eq!(standing.tools.len(), 1);
    Ok(())
}
