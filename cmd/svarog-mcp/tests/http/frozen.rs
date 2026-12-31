//! Un `project_open` figé ne fige que lui (SV-493).
//!
//! Le 25/12, une ouverture restée sans réponse a tenu le projet, et les
//! appels suivants l'ont attendu sur les fils de l'exécuteur jusqu'à ce
//! qu'aucun ne réponde plus. Ici, le fichier ouvert est un tube nommé sans
//! écrivain, dont la lecture attend sans fin ; plus de sessions que le
//! poste n'a de cœurs demandent alors le projet, et une dernière appelle un
//! outil léger. Tout le monde doit répondre. Le tube n'est jamais libéré :
//! la mort du serveur, à la fin de l'épreuve, emporte sa lecture.

#![cfg(unix)]

use std::path::Path;
use std::process::Command;
use std::sync::mpsc;
use std::thread;
use std::time::Duration;

use serde_json::json;

use crate::served::{Served, site};
use crate::session::Session;
use crate::{Outcome, TestResult};

/// Ce que l'épreuve attend une réponse qui doit venir.
const PATIENCE: Duration = Duration::from_secs(10);

/// Les sessions qui demandent le projet pendant l'ouverture figée : plus
/// que les fils de l'exécuteur d'un poste courant.
const CROWD: usize = 32;

/// Un tube nommé en `path`, par `mkfifo` lancé avec un tableau
/// d'arguments.
fn fifo(path: &Path) -> TestResult {
    let made = Command::new("mkfifo").arg(path).status()?;
    if !made.success() {
        return Err(format!("mkfifo : {made}").into());
    }
    Ok(())
}

/// Le code du refus de `timeline_inspect` dans une session neuve de `url`.
fn inspected(url: &str) -> Outcome<String> {
    let result = Session::open(url, None)?.call("timeline_inspect", &json!({}))?;
    Ok(result["structuredContent"]["code"]
        .as_str()
        .unwrap_or_default()
        .to_owned())
}

#[test]
fn a_frozen_open_leaves_every_other_session_answering() -> TestResult {
    let root = site("fige")?;
    let path = root.join("fige.svarog");
    fifo(&path)?;
    // Les fils n'ont que l'adresse : le serveur meurt avec l'épreuve, même
    // si l'un d'eux attend encore.
    let served = Served::start(&root, &[])?;
    let url = served.url("/mcp");
    let opener = url.clone();
    let arguments = json!({ "path": path.to_string_lossy() });
    // Sa réponse ne vient qu'au délai d'ouverture : personne ne l'attend.
    thread::spawn(move || {
        let _ = Session::open(&opener, None)
            .and_then(|mut session| session.call("project_open", &arguments));
    });
    thread::sleep(Duration::from_millis(300));
    let (said, codes) = mpsc::channel();
    for _ in 0..CROWD {
        let (said, url) = (said.clone(), url.clone());
        thread::spawn(move || said.send(inspected(&url).map_err(|error| error.to_string())));
    }
    for _ in 0..CROWD {
        assert_eq!(codes.recv_timeout(PATIENCE)?, Ok("no_project".to_owned()));
    }
    let light = served.session()?.call("speech_voices", &json!({}));
    assert!(light.is_ok(), "speech_voices sans réponse : {light:?}");
    let log = served.log().join("\n");
    assert!(log.contains("appel d'outil reçu"), "{log}");
    assert!(log.contains("project_open"), "{log}");
    Ok(())
}
