//! Un serveur figé ne survit pas à la fenêtre qui l'a lancé.
//!
//! Figé : il ne répond pas à `initialize` et ne lit plus son entrée, si
//! bien que la fermer ne l'arrête pas. Le binaire de la fenêtre, une fois
//! la fenêtre fermée, lâche son client puis arrête le runtime avec un
//! délai (`cmd/svarog-review/src/main.rs`) ; l'épreuve fait de même.

use std::env;
use std::fs::File;
use std::process::{self, Command};
use std::thread;
use std::time::{Duration, Instant};

use tokio::runtime::Builder;

use super::bench::{PATIENCE, TestResult, path};
use crate::client::{ChildServer, Wake, attach_child};

/// Personne à réveiller : l'épreuve ne lit aucune réponse.
struct Nobody;

impl Wake for Nobody {
    fn wake(&self) {}
}

/// Un processus qui dort dix minutes sans rien lire ni rien écrire.
#[cfg(windows)]
fn frozen() -> Command {
    let mut command = Command::new("powershell");
    command.args([
        "-NoProfile",
        "-NonInteractive",
        "-Command",
        "Start-Sleep -Seconds 600",
    ]);
    command
}

#[cfg(unix)]
fn frozen() -> Command {
    let mut command = Command::new("sleep");
    command.arg("600");
    command
}

/// Vrai tant que `pid` est un processus qui tourne.
#[cfg(windows)]
fn alive(pid: u32) -> Result<bool, Box<dyn std::error::Error>> {
    let filter = format!("PID eq {pid}");
    let listed = Command::new("tasklist")
        .args(["/FI", &filter, "/NH", "/FO", "CSV"])
        .output()?;
    let said = String::from_utf8_lossy(&listed.stdout);
    Ok(said.contains(&format!("\"{pid}\"")))
}

/// Un zombie ne tourne plus : tué, il attend seulement qu'on le ramasse,
/// ce que le runtime arrêté ne fait plus.
#[cfg(unix)]
fn alive(pid: u32) -> Result<bool, Box<dyn std::error::Error>> {
    let listed = Command::new("ps")
        .args(["-o", "stat=", "-p", &pid.to_string()])
        .output()?;
    let state = String::from_utf8_lossy(&listed.stdout);
    Ok(listed.status.success() && !state.trim_start().starts_with('Z'))
}

/// Vrai si `pid` atteint l'état `living` avant [`PATIENCE`].
///
/// Une seule lecture ne suffit pas, dans un sens comme dans l'autre : sous
/// la charge, `tasklist` ne liste pas toujours un processus qui vient de
/// naître, et une lecture unique juste après le lancement tombait une fois
/// sur vingt en « mort avant l'arrêt ».
fn reaches(pid: u32, living: bool) -> Result<bool, Box<dyn std::error::Error>> {
    let deadline = Instant::now() + PATIENCE;
    loop {
        if alive(pid)? == living {
            return Ok(true);
        }
        if Instant::now() > deadline {
            return Ok(false);
        }
        thread::sleep(Duration::from_millis(50));
    }
}

/// La mutation qu'il tue : `kill_on_drop` retiré de `child.rs`. rmcp ne
/// tue un enfant qui ne sort pas qu'après trois secondes, dans une tâche
/// que l'arrêt du runtime abandonne ; l'enfant resterait en vie.
#[test]
fn a_frozen_server_dies_when_the_runtime_of_its_window_stops() -> TestResult {
    let runtime = Builder::new_multi_thread()
        .worker_threads(1)
        .enable_all()
        .build()?;
    let journal = env::temp_dir().join(format!("sv240-fige-{}.log", process::id()));
    let server = ChildServer {
        command: frozen(),
        journal: File::create(journal)?,
        project: path()?,
        held: false,
        patience: PATIENCE,
    };
    let spawned = attach_child(runtime.handle(), server, Nobody)?;
    let pid = spawned.pid.ok_or("pid inconnu")?;
    assert!(reaches(pid, true)?, "{pid} jamais vu vivant avant l'arrêt");
    drop(spawned.link);
    runtime.shutdown_timeout(Duration::from_secs(3));
    assert!(reaches(pid, false)?, "{pid} vit encore");
    Ok(())
}
