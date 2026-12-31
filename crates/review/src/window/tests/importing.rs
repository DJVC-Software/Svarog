//! Les fichiers déposés sur la fenêtre attachée au bouchon (SV-350) : un
//! `media_import` par fichier, dans un seul échange ; un dépôt qui attend
//! l'appel en vol ; et ce qu'un refus laisse dans la barre.
//!
//! Le bouchon importe tout fichier sauf `dehors.mp4`, qu'il refuse comme le
//! serveur refuse un chemin hors de ses racines. Chaque fichier est pris
//! dans le répertoire temporaire, que rien n'écrit : seul son chemin part.

use std::env;
use std::path::{Path, PathBuf};
use std::sync::Arc;

use egui::DroppedFile;
use egui_kittest::kittest::Queryable;
use serde_json::{Value, json};

use super::rereading::busy;
use super::{Mode, Shown, TestResult, said, telling};
use crate::client::tests::bench::{like_main, outcome};
use crate::client::tests::stub::Reply;

/// Un fichier déposé sur la fenêtre, tel qu'eframe le remet : son chemin.
#[derive(Debug)]
struct File(PathBuf);

impl DroppedFile for File {
    fn path(&self) -> &Path {
        &self.0
    }

    fn bytes(&self) -> Result<Vec<u8>, String> {
        Err("jamais lu".to_owned())
    }
}

/// `media_import` refuse `dehors.mp4` et importe tout autre fichier ; la
/// sauvegarde aboutit.
fn importing(method: &str, params: &Value) -> Reply {
    let path = params["arguments"]["path"].as_str().unwrap_or_default();
    let refusal = json!({
        "code": "path_outside_roots",
        "details": { "parameter": "path" },
        "message": "path : hors des racines autorisées",
    });
    let imported = json!({ "media_id": "10", "proxy_scheduled": false });
    match params["name"].as_str() {
        Some("media_import") if path.ends_with("dehors.mp4") => outcome(&refusal, true),
        Some("media_import") => outcome(&imported, false),
        Some("project_save") => outcome(&json!({}), false),
        _ => like_main(method, params),
    }
}

/// Les fichiers `names` du répertoire temporaire, déposés sur la fenêtre
/// à l'image suivante.
fn drop_files(shown: &mut Shown, names: &[&str]) {
    for name in names {
        let file = Arc::new(File(env::temp_dir().join(name)));
        shown.harness.input_mut().dropped_files.push(file);
    }
    shown.harness.step();
}

/// Les arguments de chaque `media_import` que le bouchon a reçu.
pub(super) fn imports(shown: &Shown) -> Vec<Value> {
    let record = shown.stub.record();
    let named = |(_, params): &&(String, Value)| params["name"] == "media_import";
    let arguments = |(_, params): &(String, Value)| params["arguments"].clone();
    record
        .requests
        .iter()
        .filter(named)
        .map(arguments)
        .collect()
}

/// Les arguments de `media_import` pour le fichier `name` du répertoire
/// temporaire.
fn sent(name: &str) -> Result<Value, String> {
    let path = env::temp_dir().join(name);
    Ok(json!({ "path": path.to_str().ok_or("chemin hors UTF-8")? }))
}

/// LE CRITÈRE, contre le bouchon : deux fichiers déposés d'un coup partent
/// chacun dans un `media_import`, dans l'ordre du dépôt, puis le projet est
/// sauvegardé et relu, d'un seul échange.
///
/// La mutation qu'il tue, dans `window/files.rs` : les fichiers déposés
/// jamais lus, et rien ne part.
#[test]
fn files_dropped_on_the_window_are_imported_one_call_each() -> TestResult {
    let mut shown = Shown::new(Mode::Serve, importing)?;
    shown.until_shown("voix.wav")?;
    drop_files(&mut shown, &["plan.mp4", "voix2.wav"]);
    shown.until_answered()?;
    assert_eq!(imports(&shown), [sent("plan.mp4")?, sent("voix2.wav")?]);
    assert_eq!(shown.stub.record().most_in_flight, 1);
    Ok(())
}

/// `dehors.mp4` refusé : la barre dit son nom, puis le refus tel que le
/// serveur l'écrit, son code puis son message, et rien d'autre ne change.
///
/// La mutation qu'il tue, dans `window/bar.rs` : le nom du fichier tu, et
/// un refus que rien ne rattache à son fichier.
#[test]
fn a_refused_file_says_its_name_then_the_refusal_as_written() -> TestResult {
    let mut shown = Shown::new(Mode::Serve, importing)?;
    shown.until_shown("voix.wav")?;
    let before = said(&shown);
    drop_files(&mut shown, &["dehors.mp4"]);
    shown.until_answered()?;
    let told = [
        "dehors.mp4",
        "path_outside_roots",
        "path : hors des racines autorisées",
    ];
    assert_eq!(said(&shown), telling(&before, &told));
    Ok(())
}

/// Un fichier déposé pendant une relecture en vol attend sa réponse, puis
/// part : il n'est ni perdu, ni envoyé pendant le vol.
///
/// La mutation qu'elle tue, dans `window/files.rs` : les fichiers oubliés
/// quand le modèle ne fait pas partir leur import, et rien ne part.
#[test]
fn a_file_dropped_during_a_call_leaves_once_it_is_answered() -> TestResult {
    let mut shown = Shown::new(Mode::Serve, importing)?;
    shown.until_shown("voix.wav")?;
    shown.harness.get_by_label("Relire").click();
    shown.harness.step();
    assert!(busy(&shown), "la relecture n'est pas partie");
    drop_files(&mut shown, &["plan.mp4"]);
    assert_eq!(imports(&shown), Vec::<Value>::new());
    shown.until(|shown| !imports(shown).is_empty() && !busy(shown))?;
    assert_eq!(imports(&shown), [sent("plan.mp4")?]);
    Ok(())
}

/// Un faux zenity, qui rend le chemin de `name` du répertoire temporaire
/// quoi qu'on lui demande. Rendu une fois lancé sans « Text file busy » :
/// un processus d'une épreuve voisine a pu hériter, entre fork et exec, du
/// descripteur qui l'écrivait (SV-385).
#[cfg(unix)]
pub(super) fn fake_zenity(name: &str) -> Result<PathBuf, Box<dyn std::error::Error>> {
    use std::os::unix::fs::PermissionsExt;
    // Un script par nom choisi : deux épreuves d'un même processus
    // (`cargo test`) ne se le réécrivent pas.
    let script = env::temp_dir().join(format!("svarog-zenity-{name}-{}", std::process::id()));
    let chosen = env::temp_dir().join(name);
    std::fs::write(&script, format!("#!/bin/sh\necho '{}'\n", chosen.display()))?;
    std::fs::set_permissions(&script, std::fs::Permissions::from_mode(0o755))?;
    for _ in 0..200 {
        match std::process::Command::new(&script).output() {
            Err(error) if error.kind() == std::io::ErrorKind::ExecutableFileBusy => {
                std::thread::sleep(std::time::Duration::from_millis(5));
            }
            other => return other.map(|_| script.clone()).map_err(Into::into),
        }
    }
    Err("faux zenity toujours occupé".into())
}

/// LE CRITÈRE de SV-387 : `Importer…` ouvre le sélecteur, et le fichier
/// qu'il rend part en `media_import`, comme un dépôt.
///
/// La mutation qu'elle tue, dans `window/files.rs` : le choix du
/// sélecteur jamais repris.
#[cfg(unix)]
#[test]
fn import_opens_the_picker_and_imports_the_chosen_file() -> TestResult {
    let mut shown = Shown::wide(importing)?;
    shown.until_shown("Médias")?;
    let zenity = fake_zenity("rush.wav")?;
    if let Some(window) = shown.harness.state_mut().as_mut() {
        window.pick_with(zenity);
    }
    shown
        .harness
        .get_by_label(crate::window::library::IMPORT)
        .click();
    shown.polled(|shown| !imports(shown).is_empty())?;
    assert_eq!(imports(&shown), [sent("rush.wav")?]);
    Ok(())
}
