//! L'exemple `scene-three` du dépôt (SV-515), sans navigateur : son
//! manifeste, le navigateur introuvable dit en clair, et, devant un faux
//! Chromium qui parle le protocole `DevTools` sur ses tubes, la ligne de
//! commande, le pas de l'horloge, la progression, les requêtes servies ou
//! refusées.
//!
//! Le lanceur est lancé directement, avec l'environnement que chaque
//! épreuve choisit : `SVAROG_CHROMIUM`, `PATH` et `HOME` (où Playwright
//! range ses navigateurs) ne se posent pas sur le processus des épreuves.
//! Sans `python3`, ces épreuves rendent `Ok(())`. Le faux Chromium est un
//! script exécutable qui lit les descripteurs 3 et 4 : il n'existe que
//! sous Unix.

use std::error::Error as StdError;
use std::io::Write;
use std::path::{Path, PathBuf};
use std::process::{Command, Output, Stdio};

use serde_json::{Map, Value, json};
use svarog_media::generated::{Asked, GeneratorSpec, Output as Produced, ParamKind};

use super::blender::{error_of, python_path};
use super::running::python;
use super::{TestResult, scratch};
use crate::extension::Manifest;
use crate::extension::catalog::scan;

#[cfg(unix)]
mod faked;
mod rendering;

/// Le dossier de l'exemple, et son manifeste.
fn example() -> Result<(PathBuf, Manifest), Box<dyn StdError>> {
    let examples = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../examples/extensions");
    let found = scan(&examples)
        .into_iter()
        .find(|found| found.folder == "scene-three")
        .ok_or("exemple scene-three absent")?;
    let manifest = found.manifest.map_err(|error| error.to_string())?;
    Ok((found.dir, manifest))
}

fn page_spec(manifest: &Manifest) -> Result<&GeneratorSpec, Box<dyn StdError>> {
    Ok(manifest.generators.first().ok_or("aucun générateur")?)
}

/// La demande du contrat pour `frames` images en 64 × 36 à `rate` dans
/// `output`, les valeurs par défaut remplacées par `values`.
fn request(
    values: &Value,
    output: &Path,
    frames: u32,
    rate: &str,
) -> Result<String, Box<dyn StdError>> {
    let (_, manifest) = example()?;
    let asked = Asked {
        values: values.as_object().cloned().unwrap_or_else(Map::new),
        duration: None,
    };
    let recipe = page_spec(&manifest)?.recipe("scene-three", &asked)?;
    Ok(json!({
        "svarog_generator": 1, "generator": "page", "values": recipe.values,
        "output_dir": output, "output": "video_alpha", "duration": "1/10",
        "frame_rate": rate, "frames": frames, "width": 64, "height": 36,
    })
    .to_string())
}

/// Le lanceur de l'exemple, la demande `line` sur son entrée, le
/// navigateur cherché dans `chromium` (la variable), puis dans `home`,
/// qui sert de `PATH` et de dossier personnel.
fn launched(line: &str, chromium: Option<&Path>, home: &Path) -> Result<Output, Box<dyn StdError>> {
    let (dir, _) = example()?;
    let mut command = Command::new(python_path()?);
    command
        .arg("main.py")
        .current_dir(dir)
        .env("PATH", home)
        .env("HOME", home)
        .env_remove("SVAROG_CHROMIUM")
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped());
    if let Some(chromium) = chromium {
        command.env("SVAROG_CHROMIUM", chromium);
    }
    let mut child = command.spawn()?;
    child
        .stdin
        .take()
        .ok_or("entrée")?
        .write_all(format!("{line}\n").as_bytes())?;
    Ok(child.wait_with_output()?)
}

#[test]
fn the_example_declares_one_page_generator_with_its_settings() -> TestResult {
    let (_, manifest) = example()?;
    let spec = page_spec(&manifest)?;
    assert_eq!(manifest.generators.len(), 1);
    assert_eq!(spec.id, "page");
    assert_eq!(spec.output, Produced::VideoAlpha);
    let names: Vec<&str> = spec
        .params
        .iter()
        .map(|param| param.name.as_str())
        .collect();
    assert_eq!(
        names,
        [
            "page",
            "shape",
            "shape_color",
            "rotation",
            "text",
            "text_color",
            "background",
            "transparent"
        ]
    );
    assert_eq!(
        spec.params[0].kind,
        ParamKind::File {
            extensions: vec!["html".into(), "htm".into()]
        }
    );
    Ok(())
}

#[test]
fn a_missing_browser_is_said_in_plain_words() -> TestResult {
    if !python() {
        return Ok(());
    }
    let dir = scratch("sans-chromium")?;
    let output = launched(&request(&json!({}), &dir, 3, "30/1")?, None, &dir)?;
    assert!(!output.status.success());
    let reason = error_of(&output).ok_or("aucune ligne error")?;
    assert!(reason.starts_with("Chromium introuvable"), "{reason}");
    assert!(
        reason.contains("SVAROG_CHROMIUM"),
        "le recours est nommé : {reason}"
    );
    std::fs::remove_dir_all(dir)?;
    Ok(())
}

#[test]
fn a_set_browser_path_that_leads_nowhere_is_named() -> TestResult {
    if !python() {
        return Ok(());
    }
    let dir = scratch("chromium-faux-chemin")?;
    let nowhere = dir.join("chromium-absent");
    let output = launched(&request(&json!({}), &dir, 3, "30/1")?, Some(&nowhere), &dir)?;
    let reason = error_of(&output).ok_or("aucune ligne error")?;
    assert!(
        reason.contains(&nowhere.display().to_string()),
        "le chemin réglé est cité : {reason}"
    );
    std::fs::remove_dir_all(dir)?;
    Ok(())
}

#[test]
fn a_chosen_page_that_does_not_exist_is_named() -> TestResult {
    if !python() {
        return Ok(());
    }
    let dir = scratch("page-absente")?;
    let page = dir.join("absente.html");
    let output = launched(
        &request(&json!({"page": page}), &dir, 3, "30/1")?,
        None,
        &dir,
    )?;
    let reason = error_of(&output).ok_or("aucune ligne error")?;
    assert!(reason.starts_with("page introuvable"), "{reason}");
    std::fs::remove_dir_all(dir)?;
    Ok(())
}
