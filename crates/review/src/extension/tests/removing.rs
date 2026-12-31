//! Désinstaller depuis Réglages (SV-511) : le processus de l'extension
//! s'arrête d'abord, par le Recharger que la fenêtre mène, puis son
//! dossier s'efface.
//!
//! Le processus se reconnaît à son répertoire courant, le dossier de
//! l'extension, lu dans `/proc` : Linux seulement.
#![cfg(target_os = "linux")]

use std::error::Error as StdError;
use std::fs;
use std::path::Path;
use std::sync::Arc;
use std::time::{Duration, Instant};

use egui_kittest::kittest::Queryable;
use tokio::runtime::Builder;

use super::managing::harness;
use super::scratch::Dir;
use crate::client::Wake;
use crate::extension::{Bench, MANIFEST, Session, Trust, scan};

type TestResult = Result<(), Box<dyn StdError>>;

/// Une extension qui ne répond jamais : un processus qui dure.
const SLEEPER: &str = "name = \"dormeuse\"\ntitle = \"Dormeuse\"\nversion = \"1\"\n\
                       command = [\"sleep\", \"30\"]\n";

struct Asleep;

impl Wake for Asleep {
    fn wake(&self) {}
}

/// Vrai si un processus a `dir` pour répertoire courant.
fn running_in(dir: &Path) -> bool {
    let Ok(entries) = fs::read_dir("/proc") else {
        return false;
    };
    entries
        .filter_map(Result::ok)
        .any(|entry| fs::read_link(entry.path().join("cwd")).is_ok_and(|cwd| cwd == dir))
}

fn until(what: &str, done: impl Fn() -> bool) -> TestResult {
    let deadline = Instant::now() + Duration::from_secs(10);
    while !done() {
        if Instant::now() > deadline {
            return Err(format!("{what} : attendu en vain").into());
        }
        std::thread::sleep(Duration::from_millis(20));
    }
    Ok(())
}

/// La dormeuse installée sous `site` et activée : son dossier, et la
/// confiance qui l'active.
fn sleeper(site: &Dir) -> Result<(std::path::PathBuf, Trust), Box<dyn StdError>> {
    let root = site.join("extensions");
    fs::create_dir_all(root.join("dormeuse"))?;
    fs::write(root.join("dormeuse").join(MANIFEST), SLEEPER)?;
    let mut trust = Trust::default();
    for found in scan(&root) {
        trust.set(&found, true);
    }
    Ok((fs::canonicalize(root.join("dormeuse"))?, trust))
}

/// LE CRITÈRE : après confirmation, le processus de l'extension est
/// arrêté par la relance sans elle, et son dossier ne s'efface qu'ensuite.
///
/// Les mutations qu'il tue : un dossier effacé sous un processus qui
/// tourne encore ; une désinstallation qui ne rend pas les actives sans
/// elle, et laisse le processus vivre ; une extension effacée sans
/// confirmation.
#[test]
fn removing_stops_the_process_then_erases_the_folder() -> TestResult {
    let site = Dir::new("desinstaller")?;
    let (dir, trust) = sleeper(&site)?;
    let runtime = Builder::new_multi_thread()
        .worker_threads(1)
        .enable_all()
        .build()?;
    let mut harness = harness(site.join("extensions"), trust);
    let session = Session {
        server: String::new(),
        token: None,
        project: String::new(),
    };
    let wake: Arc<dyn Wake> = Arc::new(Asleep);
    let actives = harness.state().actives();
    let journals = site.join("journaux");
    let mut bench = Bench::start(runtime.handle(), actives, &journals, (session, wake));
    until("le lancement", || running_in(&dir))?;
    harness.get_by_label("Désinstaller…").click();
    harness.run();
    assert!(dir.is_dir(), "effacée sans confirmation");
    harness.get_by_label("Désinstaller").click();
    harness.run();
    assert!(dir.is_dir(), "effacée avant l'arrêt de son processus");
    let actives = harness
        .state_mut()
        .take_reload()
        .ok_or("aucune relance demandée")?;
    assert!(actives.is_empty());
    bench.reload(actives);
    until("l'arrêt du processus", || !running_in(&dir))?;
    harness.run();
    assert!(!dir.exists(), "dossier resté");
    assert!(
        harness
            .query_by_label("« dormeuse » désinstallée.")
            .is_some()
    );
    drop(bench);
    Ok(())
}
