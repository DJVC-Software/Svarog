//! Une génération menée contre un vrai processus Python : ses valeurs et
//! sa progression, son échec dit en clair, sa borne, son arrêt quand on
//! la lâche.

use std::collections::BTreeMap;
use std::error::Error as StdError;
use std::fs;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::sync::{Arc, Mutex};
use std::time::Duration;

use svarog_media::generated::{Output, Recipe};
use svarog_timeline::{FrameRate, Timecode};

use super::super::{Demand, RunError, generate};
use super::{TestResult, scratch};

pub(super) fn python() -> bool {
    Command::new("python3")
        .arg("--version")
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .status()
        .is_ok_and(|status| status.success())
}

/// Une génération par le script `script`, écrit dans `dir`.
fn demand(dir: &Path, script: &str, limit: Duration) -> Result<Demand, Box<dyn StdError>> {
    fs::write(dir.join("main.py"), script)?;
    let output = dir.join("sortie");
    fs::create_dir_all(&output)?;
    Ok(Demand {
        command: vec!["python3".into(), "main.py".into()],
        dir: dir.to_path_buf(),
        journal: dir.join("journal.log"),
        recipe: Recipe {
            extension: "graphes".into(),
            generator: "courbe".into(),
            output: Output::Video,
            values: BTreeMap::from([("title".into(), serde_json::json!("Loyers"))]),
            duration: Timecode::new(1, 3)?,
            frame_rate: FrameRate::FPS_25,
            width: 64,
            height: 36,
        },
        output,
        limit,
    })
}

/// Le script lit la demande et l'écrit telle quelle dans son dossier :
/// ce qu'il a reçu est ce que le contrat promet.
const ECHO: &str = r#"
import json, os, sys
asked = json.loads(sys.stdin.readline())
print("pas du JSON", flush=True)
print(json.dumps({"progress": 0.5}), flush=True)
with open(os.path.join(asked["output_dir"], "asked.json"), "w") as f:
    json.dump(asked, f)
print(json.dumps({"progress": 1.0}), flush=True)
"#;

#[tokio::test]
async fn a_generation_receives_the_values_and_says_its_progress() -> TestResult {
    if !python() {
        return Ok(());
    }
    let dir = scratch("echo")?;
    let demand = demand(&dir, ECHO, Duration::from_secs(30))?;
    let heard = Arc::new(Mutex::new(Vec::new()));
    let sink = Arc::clone(&heard);
    let output = demand.output.clone();
    generate(demand, move |fraction| {
        if let Ok(mut heard) = sink.lock() {
            heard.push(fraction);
        }
    })
    .await?;
    let asked: serde_json::Value =
        serde_json::from_str(&fs::read_to_string(output.join("asked.json"))?)?;
    assert_eq!(asked["values"]["title"], "Loyers");
    assert_eq!(asked["frames"], 9, "1/3 s à 25 i/s, arrondi au-dessus");
    assert_eq!(asked["svarog_generator"], 1);
    assert_eq!(*heard.lock().map_err(|_| "verrou")?, [0.5, 1.0]);
    fs::remove_dir_all(dir)?;
    Ok(())
}

#[tokio::test]
async fn a_failed_generation_says_why_in_plain_words() -> TestResult {
    if !python() {
        return Ok(());
    }
    let dir = scratch("fail")?;
    let script = "import json, sys\nprint(json.dumps({'error': 'pycairo manque : pip install pycairo'}))\nsys.exit(3)\n";
    let refused = generate(demand(&dir, script, Duration::from_secs(30))?, |_| {}).await;
    assert_eq!(
        refused,
        Err(RunError::Failed(
            "pycairo manque : pip install pycairo".into()
        ))
    );
    fs::remove_dir_all(dir)?;
    Ok(())
}

#[tokio::test]
async fn a_generation_that_writes_nothing_is_refused() -> TestResult {
    if !python() {
        return Ok(());
    }
    let dir = scratch("empty")?;
    let refused = generate(
        demand(
            &dir,
            "import sys\nsys.stdin.read()\n",
            Duration::from_secs(30),
        )?,
        |_| {},
    )
    .await;
    assert_eq!(refused, Err(RunError::Empty));
    fs::remove_dir_all(dir)?;
    Ok(())
}

/// Écrit son pid, puis attend sans fin : ce qu'il faut arrêter.
const SLEEPER: &str = r#"
import os, sys, time
sys.stdin.readline()
with open(os.path.join(os.path.dirname(os.path.abspath(__file__)), "pid"), "w") as f:
    f.write(str(os.getpid()))
time.sleep(600)
"#;

#[tokio::test]
async fn a_generation_beyond_its_bound_is_stopped() -> TestResult {
    if !python() {
        return Ok(());
    }
    let dir = scratch("bound")?;
    let refused = generate(demand(&dir, SLEEPER, Duration::from_secs(2))?, |_| {}).await;
    assert_eq!(refused, Err(RunError::TimedOut(Duration::from_secs(2))));
    // Sous Windows, un processus qui finit de mourir tient encore son
    // dossier (SV-524) ; sous Linux, un processus pas encore attendu reste
    // dans /proc : le retour vient après sa vraie fin, pas avant.
    let pid = fs::read_to_string(dir.join("pid"))?;
    assert!(
        !cfg!(target_os = "linux") || !Path::new(&format!("/proc/{}", pid.trim())).exists(),
        "le générateur n'est pas attendu quand la borne rend la main"
    );
    assert!(gone(&dir).await?, "le processus est arrêté");
    released(&dir).await?;
    Ok(())
}

#[tokio::test]
async fn a_generation_let_go_stops_its_process() -> TestResult {
    if !python() {
        return Ok(());
    }
    let dir = scratch("cancel")?;
    let demand = demand(&dir, SLEEPER, Duration::from_secs(600))?;
    let task = tokio::spawn(generate(demand, |_| {}));
    for _ in 0..100 {
        if dir.join("pid").is_file() {
            break;
        }
        tokio::time::sleep(Duration::from_millis(50)).await;
    }
    task.abort();
    assert!(task.await.is_err_and(|error| error.is_cancelled()));
    assert!(gone(&dir).await?, "le processus est arrêté");
    released(&dir).await?;
    Ok(())
}

/// Efface `dir`. Une génération lâchée tue son processus sans l'attendre :
/// sous Windows, il finit de mourir après, son dossier encore tenu
/// (`ERROR_SHARING_VIOLATION`) ; on réessaie donc dix secondes au plus
/// (SV-534).
async fn released(dir: &Path) -> Result<(), Box<dyn StdError>> {
    const SHARING_VIOLATION: i32 = 32;
    for _ in 0..500 {
        match fs::remove_dir_all(dir) {
            Err(error) if error.raw_os_error() == Some(SHARING_VIOLATION) => {
                tokio::time::sleep(Duration::from_millis(20)).await;
            }
            done => return Ok(done?),
        }
    }
    Ok(fs::remove_dir_all(dir)?)
}

/// Vrai quand le processus dont le pid est dans `dir/pid` n'existe plus,
/// ou n'est plus qu'un zombie, dans les cinq secondes.
async fn gone(dir: &Path) -> Result<bool, Box<dyn StdError>> {
    let pid = fs::read_to_string(dir.join("pid"))?;
    Ok(ended(pid.trim()).await)
}

/// Vrai quand le processus `pid` n'existe plus, ou n'est plus qu'un
/// zombie, dans les cinq secondes. Ailleurs que sous Linux, rien ne se
/// lit : seul l'arrêt de la tâche est éprouvé.
pub(super) async fn ended(pid: &str) -> bool {
    if !cfg!(target_os = "linux") {
        return true;
    }
    let stat = PathBuf::from(format!("/proc/{pid}/stat"));
    for _ in 0..100 {
        let state = fs::read_to_string(&stat).unwrap_or_default();
        let running = state
            .rsplit(')')
            .next()
            .and_then(|rest| rest.split_whitespace().next())
            .is_some_and(|letter| letter != "Z");
        if !running {
            return true;
        }
        tokio::time::sleep(Duration::from_millis(50)).await;
    }
    false
}
