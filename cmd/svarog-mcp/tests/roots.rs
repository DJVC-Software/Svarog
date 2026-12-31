//! Ce que `--root` borne, mesuré sur le binaire.
//!
//! C'est le seul endroit où les trois pièces de la première étape de
//! SV-164 se rencontrent : l'analyseur de la ligne de commande
//! (`args.rs`), `Roots::declare`, et la garde que les outils consultent.
//! Chacune a ses tests ; aucun ne les relie. Les tests de la bibliothèque
//! construisent leurs `Roots` eux-mêmes (`testing.rs`) et ne traversent
//! jamais `main.rs`, si bien qu'un `--root` devenu no-op ne ferait tomber
//! aucun d'entre eux.

mod client;

use std::fs;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};

use serde_json::{Value, json};

use crate::client::{Server, TestResult, initialize_request};

/// Un répertoire à soi sous la cible, vide.
fn test_dir(name: &str) -> Result<PathBuf, Box<dyn std::error::Error>> {
    let dir =
        Path::new(env!("CARGO_TARGET_TMPDIR")).join(format!("sv164-{name}-{}", std::process::id()));
    let _ = fs::remove_dir_all(&dir);
    fs::create_dir_all(&dir)?;
    Ok(dir)
}

/// Le chemin, tel qu'un paramètre d'outil le porte.
fn written(path: &Path) -> String {
    path.to_string_lossy().into_owned()
}

/// Les paramètres d'un `project_new` en `path`.
fn new_params(path: &Path) -> Value {
    json!({
        "path": written(path),
        "name": "Racines",
        "frame_rate": "25/1",
        "resolution": { "width": 1920, "height": 1080 },
    })
}

/// L'appel d'outil `name`, sous l'identifiant `id`.
fn call(id: u64, name: &str, arguments: &Value) -> Value {
    json!({
        "jsonrpc": "2.0", "id": id, "method": "tools/call",
        "params": { "name": name, "arguments": arguments },
    })
}

/// `--root` borne le serveur que le binaire lance.
///
/// La mutation qu'il tue : remplacer `Roots::declare(&args.roots)` par
/// `Roots::declare(&[])` dans `main.rs`. Le drapeau deviendrait un no-op
/// silencieux — le serveur se bornerait au répertoire courant, celui de
/// `cargo`, quoi que l'opérateur écrive — et toute la suite resterait
/// verte. Vérifié : la mutation fait tomber ce test.
///
/// Les deux moitiés comptent : sans celle qui accepte, une garde qui
/// refuserait tout passerait.
#[test]
fn the_root_flag_bounds_the_server_it_starts() -> TestResult {
    let racine = test_dir("racine")?;
    let dehors = test_dir("dehors")?;
    let mut server = Server::spawn_with(&["--root", &written(&racine)], &[])?;
    server.send(&initialize_request(1, "2025-06-18"))?;
    server.next_message()?;
    server.send(&json!({ "jsonrpc": "2.0", "method": "notifications/initialized" }))?;

    // Hors de la racine déclarée : refusé, et rien n'est écrit.
    let cible = dehors.join("neuf.svarog");
    server.send(&call(2, "project_new", &new_params(&cible)))?;
    let reply = server.next_message()?;
    assert_eq!(reply["result"]["isError"], json!(true), "{reply}");
    assert_eq!(
        reply["result"]["structuredContent"]["code"],
        json!("path_outside_roots"),
        "{reply}"
    );

    // Sous la racine déclarée : accepté.
    let dedans = racine.join("neuf.svarog");
    server.send(&call(3, "project_new", &new_params(&dedans)))?;
    let reply = server.next_message()?;
    assert_ne!(reply["result"]["isError"], json!(true), "{reply}");

    let status = server.close()?;
    assert!(status.success(), "sortie {status}");
    // stdout est le transport : après la dernière réponse, plus rien.
    assert!(server.drain()?.is_empty());
    assert!(!cible.exists(), "{}", cible.display());
    Ok(())
}

/// Une racine qu'on ne peut pas poser arrête le démarrage sur le code 2,
/// ce que le journal des tickets publie comme un comportement.
///
/// La mutation qu'il tue : retirer `| Self::Roots(_)` du bras du code 2
/// dans `main.rs`, qui ferait retomber la variante sur `ExitCode::FAILURE`.
/// Vérifié : la mutation fait tomber ce test. Les deux causes comptent —
/// une racine absente (`Unresolvable`) et une racine qui est un fichier
/// (`NotADirectory`) sont deux variantes distinctes.
#[test]
fn a_root_that_cannot_be_posed_stops_the_start_with_code_two() -> TestResult {
    let dir = test_dir("racine-impossible")?;
    let absente = dir.join("jamais-créée");
    let fichier = dir.join("racine.txt");
    fs::write(&fichier, "pas un répertoire")?;
    for racine in [&absente, &fichier] {
        let output = Command::new(env!("CARGO_BIN_EXE_svarog-mcp"))
            .args(["--root", &written(racine)])
            // Le démarrage refusé s'arrête avant le cache ; un `--root`
            // devenu no-op, lui, l'écrirait, et un répertoire partagé le
            // mettrait en course avec les autres serveurs (`own_cache` du
            // client).
            .env("SVAROG_CACHE_DIR", dir.join("cache"))
            .stdin(Stdio::null())
            .output()?;
        assert_eq!(
            output.status.code(),
            Some(2),
            "{} : {}",
            racine.display(),
            output.status
        );
        // stdout est le transport : un démarrage refusé n'y écrit rien.
        assert!(output.stdout.is_empty(), "stdout : {:?}", output.stdout);
        let stderr = String::from_utf8_lossy(&output.stderr);
        assert!(stderr.contains("racine"), "{stderr}");
    }
    Ok(())
}
