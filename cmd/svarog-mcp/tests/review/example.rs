//! L'extension d'exemple (`examples/extensions/marqueur`, SV-408) contre
//! le vrai `svarog-mcp` : la fenêtre sert le projet en HTTP, lance
//! l'extension Python, l'appelle à la tête de lecture ; le marqueur arrive
//! par le serveur, la fenêtre le voit, et Ctrl+Z le défait.
//!
//! **Sans Python ou sans le SDK MCP**, l'épreuve n'est pas jouée et le dit
//! sur stderr : l'exemple dépend d'un paquet que le dépôt n'installe pas
//! (`pip install --user mcp`).

use std::error::Error as StdError;
use std::fs::{self, File};
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::sync::{Arc, mpsc};
use std::time::{Duration, Instant};

use serde_json::Map;
use svarog_review::{
    Bench, Call, Delivery, Edit, Here, Outcome, ProjectPath, Request, ServedServer, Session,
    Standing, Status, Wake, attach_served, scan,
};

use super::{Bell, Bounded, PATIENCE, Site, TestResult, montage, next};

/// Le libellé que l'épreuve fait poser.
const LABEL: &str = "posé-par-l-exemple";

/// Personne à réveiller : l'épreuve relit le tableau en boucle.
pub(super) struct Asleep;

impl Wake for Asleep {
    fn wake(&self) {}
}

/// Le dossier de l'exemple, s'il peut tourner ici.
#[expect(
    clippy::print_stderr,
    reason = "une épreuve non jouée se dit au lecteur du journal de test, qui n'a que stderr"
)]
pub(super) fn example(test: &str) -> Option<PathBuf> {
    let probe = Command::new("python3")
        .args([
            "-c",
            "import mcp.server.mcpserver, mcp.client.client, httpx2",
        ])
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .status();
    if probe.is_ok_and(|status| status.success()) {
        let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../examples/extensions");
        return Some(root);
    }
    eprintln!("{test} : python3 ou le SDK MCP 2 (`pip install --user mcp`) absent ; non joué");
    None
}

/// L'exemple du dossier `folder` de `examples`, seul.
pub(super) fn only(examples: &Path, folder: &str) -> Vec<svarog_review::Found> {
    scan(examples)
        .into_iter()
        .filter(|found| found.folder == folder)
        .collect()
}

/// Le tableau de la première extension de `bench`, une fois que `ready`
/// le dit, ou l'erreur qui montre le dernier.
pub(super) fn until(
    bench: &Bench,
    ready: impl Fn(&Standing) -> bool,
) -> Result<Standing, Box<dyn StdError>> {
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

/// LE CRITÈRE : l'extension d'exemple pose un marqueur à la tête de
/// lecture par le serveur ; la fenêtre le voit, et Ctrl+Z le défait.
///
/// Les mutations qu'il tue : l'objet `svarog` sans le jeton, que la porte
/// refuserait ; la tête de lecture mal écrite, que `set_marker` refuserait ;
/// le marqueur écrit hors de l'historique, que l'annulation ne défairait
/// pas.
#[test]
fn the_example_places_a_marker_through_the_server_and_undo_removes_it() -> TestResult {
    let Some(examples) = example("the_example_places_a_marker") else {
        return Ok(());
    };
    let site = Site::new("exemple-marqueur")?;
    if !montage::write(&site, "the_example_places_a_marker")? {
        return Ok(());
    }
    let runtime = Bounded::new()?;
    let handle = runtime.runtime()?.handle();
    let (bell, rings) = mpsc::channel();
    let attached = attach_served(handle, served(&site)?, Bell(bell))?;
    let mut link = attached.link;
    assert_eq!(next(&mut link, &rings)?, Delivery::Ready);
    link.send(Call::Read);
    assert!(matches!(next(&mut link, &rings)?, Delivery::Read { .. }));

    let journals = site.dir.join("journaux");
    let bench = launched(handle, &examples, &journals, attached.session)?;
    placed(&bench, &journals)?;

    assert_eq!(next(&mut link, &rings)?, Delivery::Changed);
    link.send(Call::Reread);
    let Delivery::Read { scene, .. } = next(&mut link, &rings)? else {
        return Err("relecture sans scène".into());
    };
    assert!(
        format!("{scene:?}").contains(LABEL),
        "marqueur absent de la scène"
    );
    link.send(Call::Write(Edit::undo()));
    let Delivery::Wrote { said: None, scene } = next(&mut link, &rings)? else {
        return Err("annulation refusée".into());
    };
    assert!(
        !format!("{scene:?}").contains(LABEL),
        "marqueur resté après Ctrl+Z"
    );
    assert!(!fs::read_to_string(site.project())?.contains(LABEL));
    Ok(())
}

/// L'exemple de `examples` lancé sur `runtime`, montant par `session`.
fn launched(
    runtime: &tokio::runtime::Handle,
    examples: &Path,
    journals: &Path,
    session: Session,
) -> Result<Bench, Box<dyn StdError>> {
    let found = scan(examples)
        .into_iter()
        .find(|found| found.folder == "marqueur");
    let wake: Arc<dyn Wake> = Arc::new(Asleep);
    let actives = vec![found.ok_or("exemple absent")?];
    Ok(Bench::start(runtime, actives, journals, (session, wake)))
}

/// Le serveur de `site`, à servir en HTTP.
pub(super) fn served(site: &Site) -> Result<ServedServer, Box<dyn StdError>> {
    Ok(ServedServer {
        command: site.server(),
        journal: File::create(site.dir.join("servi.log"))?,
        project: ProjectPath::new(site.project())?,
        patience: PATIENCE,
    })
}

/// L'outil de l'exemple appelé à la tête de lecture 1/1, jusqu'à sa
/// réponse ; son journal dit pourquoi s'il échoue.
fn placed(bench: &Bench, journals: &Path) -> TestResult {
    until(bench, |standing| standing.status == Status::Ready)?;
    let mut arguments = Map::new();
    arguments.insert("label".into(), LABEL.into());
    let request = Request {
        tool: "place_marker".into(),
        arguments,
    };
    let here = Here {
        playhead: "1/1".into(),
        selection: Vec::new(),
    };
    bench.call(0, request, &here);
    let standing = until(bench, |standing| standing.last.is_some())?;
    let answered = matches!(
        &standing.last,
        Some((_, Outcome::Answered { error: false, .. }))
    );
    let log = fs::read_to_string(journals.join("marqueur.log")).unwrap_or_default();
    assert!(answered, "{standing:?}\n{log}");
    Ok(())
}
