//! Le lanceur devant un faux Chromium : un script exécutable qui note ses
//! arguments et chaque message `DevTools` reçu sur le descripteur 3, répond
//! sur le 4 comme le vrai, et demande, au chargement, les adresses qu'on
//! lui donne, comme une page le ferait.

use std::error::Error as StdError;
use std::fs;
use std::os::unix::fs::PermissionsExt;
use std::path::{Path, PathBuf};

use base64::Engine;
use serde_json::{Value, json};

use super::super::blender::{error_of, python_path, said};
use super::super::running::python;
use super::super::{TestResult, scratch};
use super::{launched, request};

/// Le faux navigateur. `config.json`, à côté, dit ce que la page définit
/// (`kind`) et quelles adresses elle demande au chargement (`urls`).
const FAKE: &str = r#"
import base64, json, os, sys
here = os.path.dirname(os.path.abspath(__file__))
config = json.load(open(os.path.join(here, "config.json")))
json.dump(sys.argv[1:], open(os.path.join(here, "argv.json"), "w"))
log = open(os.path.join(here, "messages.jsonl"), "w")

def send(message):
    data = json.dumps(message).encode() + b"\0"
    while data:
        data = data[os.write(4, data):]

pending = b""
while True:
    chunk = os.read(3, 65536)
    if not chunk:
        sys.exit(0)
    pending += chunk
    while b"\0" in pending:
        raw, pending = pending.split(b"\0", 1)
        message = json.loads(raw)
        log.write(raw.decode() + "\n")
        log.flush()
        method, result = message["method"], {}
        if method == "Target.getTargets":
            result = {"targetInfos": [{"type": "page", "targetId": "T"}]}
        elif method == "Target.attachToTarget":
            result = {"sessionId": "S"}
        elif method == "Runtime.evaluate" and "typeof" in message["params"]["expression"]:
            result = {"result": {"type": "string", "value": config["kind"]}}
        elif method == "Page.captureScreenshot":
            result = {"data": base64.b64encode(b"image").decode()}
        send({"id": message["id"], "result": result, "sessionId": "S"})
        if method == "Browser.close":
            sys.exit(0)
        if method == "Page.navigate":
            for index, url in enumerate(config["urls"]):
                paused = {"requestId": str(index), "request": {"url": url}}
                send({"method": "Fetch.requestPaused", "params": paused, "sessionId": "S"})
            send({"method": "Page.loadEventFired", "params": {}, "sessionId": "S"})
"#;

/// Un faux Chromium dans `dir`, dont la page définit `kind` et demande `urls`.
pub(super) fn fake(dir: &Path, kind: &str, urls: &[&str]) -> Result<PathBuf, Box<dyn StdError>> {
    fs::write(
        dir.join("config.json"),
        json!({"kind": kind, "urls": urls}).to_string(),
    )?;
    let path = dir.join("chromium");
    fs::write(&path, format!("#!{}\n{FAKE}", python_path()?.display()))?;
    fs::set_permissions(&path, fs::Permissions::from_mode(0o755))?;
    Ok(path)
}

/// Les messages que le faux navigateur a reçus, dans l'ordre.
fn messages(dir: &Path) -> Result<Vec<Value>, Box<dyn StdError>> {
    fs::read_to_string(dir.join("messages.jsonl"))?
        .lines()
        .map(|line| Ok(serde_json::from_str(line)?))
        .collect()
}

/// Les messages de la méthode `method`.
fn sent<'a>(all: &'a [Value], method: &str) -> Vec<&'a Value> {
    all.iter()
        .filter(|message| message["method"] == method)
        .collect()
}

/// Le lanceur devant un faux navigateur, sur `frames` images à `rate`.
fn rendered(dir: &Path, values: &Value, frames: u32, rate: &str) -> TestResult {
    let output = dir.join("images");
    fs::create_dir_all(&output)?;
    let browser = dir.join("chromium");
    let ran = launched(
        &request(values, &output, frames, rate)?,
        Some(&browser),
        dir,
    )?;
    assert!(ran.status.success(), "{:?}", said(&ran));
    Ok(())
}

/// LE CRITÈRE : le navigateur part sans fenêtre, piloté par ses tubes,
/// dans un profil jetable effacé après la génération.
#[test]
fn the_browser_runs_headless_on_pipes_in_a_throwaway_profile() -> TestResult {
    if !python() {
        return Ok(());
    }
    let dir = scratch("faux-chromium-ligne")?;
    fake(&dir, "function", &[])?;
    rendered(&dir, &json!({}), 2, "30/1")?;
    let args: Vec<String> = serde_json::from_str(&fs::read_to_string(dir.join("argv.json"))?)?;
    assert_eq!(args[..2], ["--headless", "--remote-debugging-pipe"]);
    assert!(
        !args.iter().any(|arg| arg.contains("remote-debugging-port")),
        "aucun port"
    );
    let profile = args
        .iter()
        .find_map(|arg| arg.strip_prefix("--user-data-dir="))
        .ok_or("aucun profil")?;
    assert!(!Path::new(profile).exists(), "le profil est effacé");
    fs::remove_dir_all(dir)?;
    Ok(())
}

/// LE CRITÈRE : chaque image reçoit son instant exact, `n × den / num`,
/// jamais celui d'une horloge.
#[test]
fn each_frame_is_drawn_at_its_exact_instant() -> TestResult {
    if !python() {
        return Ok(());
    }
    let dir = scratch("faux-chromium-horloge")?;
    fake(&dir, "function", &[])?;
    rendered(&dir, &json!({}), 4, "30000/1001")?;
    let all = messages(&dir)?;
    let drawn: Vec<String> = sent(&all, "Runtime.evaluate")
        .into_iter()
        .filter_map(|message| message["params"]["expression"].as_str())
        .filter(|expression| expression.starts_with("window.svarogFrame("))
        .map(str::to_owned)
        .collect();
    let expected: Vec<String> = (0..4)
        .map(|n| {
            format!(
                "window.svarogFrame({:?}, {n})",
                f64::from(n) * 1001.0 / 30000.0
            )
        })
        .collect();
    assert_eq!(drawn, expected);
    assert_eq!(sent(&all, "Page.captureScreenshot").len(), 4);
    assert_eq!(
        fs::read(dir.join("images/00004.png"))?,
        b"image",
        "la capture est écrite"
    );
    fs::remove_dir_all(dir)?;
    Ok(())
}

#[test]
fn each_captured_frame_is_a_progress_line() -> TestResult {
    if !python() {
        return Ok(());
    }
    let dir = scratch("faux-chromium-progression")?;
    fake(&dir, "function", &[])?;
    let output = dir.join("images");
    fs::create_dir_all(&output)?;
    let browser = dir.join("chromium");
    let ran = launched(
        &request(&json!({}), &output, 4, "30/1")?,
        Some(&browser),
        &dir,
    )?;
    let progress: Vec<f64> = said(&ran)
        .iter()
        .filter_map(|line| line.get("progress").and_then(Value::as_f64))
        .collect();
    assert_eq!(progress, [0.25, 0.5, 0.75, 1.0]);
    fs::remove_dir_all(dir)?;
    Ok(())
}

#[test]
fn a_page_without_svarog_frame_is_refused_in_plain_words() -> TestResult {
    if !python() {
        return Ok(());
    }
    let dir = scratch("faux-chromium-sans-frame")?;
    let browser = fake(&dir, "undefined", &[])?;
    let ran = launched(&request(&json!({}), &dir, 2, "30/1")?, Some(&browser), &dir)?;
    assert!(!ran.status.success());
    let reason = error_of(&ran).ok_or("aucune ligne error")?;
    assert!(reason.contains("window.svarogFrame"), "{reason}");
    fs::remove_dir_all(dir)?;
    Ok(())
}

/// Les réponses du lanceur aux requêtes de la page, par numéro de requête.
fn answers(all: &[Value]) -> Vec<(String, Value)> {
    all.iter()
        .filter(|message| {
            message["method"] == "Fetch.fulfillRequest" || message["method"] == "Fetch.failRequest"
        })
        .map(|message| {
            let verdict = message["method"].as_str().unwrap_or_default().to_owned();
            (verdict, message["params"].clone())
        })
        .collect()
}

/// Le corps d'une réponse servie, en texte.
fn body(answer: &Value) -> Result<String, Box<dyn StdError>> {
    let encoded = answer["body"].as_str().unwrap_or_default();
    Ok(String::from_utf8(
        base64::engine::general_purpose::STANDARD.decode(encoded)?,
    )?)
}

/// LE CRITÈRE : la page n'a que son dossier et three.js ; une adresse hors
/// du poste est refusée, un chemin qui sort du dossier ne sert rien.
#[test]
fn the_page_gets_its_folder_and_three_and_nothing_else() -> TestResult {
    if !python() {
        return Ok(());
    }
    let dir = scratch("faux-chromium-requetes")?;
    let site = dir.join("site");
    fs::create_dir_all(&site)?;
    fs::write(
        site.join("page.html"),
        "<html><head></head><body></body></html>",
    )?;
    fs::write(dir.join("secret.txt"), "secret")?;
    fake(
        &dir,
        "function",
        &[
            "http://scene.localhost/page.html",
            "http://scene.localhost/svarog/three.module.min.js",
            "http://scene.localhost/../secret.txt",
            "http://scene.localhost/%2e%2e/secret.txt",
            "https://cdn.example.org/three.js",
        ],
    )?;
    rendered(&dir, &json!({"page": site.join("page.html")}), 1, "30/1")?;
    let answered = answers(&messages(&dir)?);
    assert_eq!(answered.len(), 5, "chaque requête a sa réponse");
    assert!(
        body(&answered[0].1)?.contains(r#"<head><script type="importmap">"#),
        "la table d'import vient avant tout script"
    );
    assert!(
        body(&answered[1].1)?.contains("@license"),
        "three.js est servi"
    );
    assert_eq!(answered[2].1["responseCode"], 404);
    assert_eq!(answered[3].1["responseCode"], 404);
    assert_eq!(answered[4].0, "Fetch.failRequest");
    assert_eq!(answered[4].1["errorReason"], "BlockedByClient");
    fs::remove_dir_all(dir)?;
    Ok(())
}
