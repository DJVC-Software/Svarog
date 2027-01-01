//! L'exemple `scene-blender` du dépôt (SV-514), sans Blender : son
//! manifeste, Blender introuvable dit en clair, et, devant un faux Blender
//! qui note ses arguments, la ligne de commande construite, la
//! progression lue dans sa sortie, ses échecs traduits.
//!
//! Le lanceur est lancé directement, avec l'environnement que chaque
//! épreuve choisit : `SVAROG_BLENDER` et le `PATH` ne se posent pas sur le
//! processus des épreuves, que d'autres partagent. Sans `python3`, ces
//! épreuves rendent `Ok(())`, comme celles de `running.rs`. Le faux
//! Blender est un script exécutable : sous Windows, qui n'exécute pas un
//! script par son en-tête, ces épreuves-là n'existent pas.

use std::error::Error as StdError;
use std::io::Write;
use std::path::{Path, PathBuf};
use std::process::{Command, Output, Stdio};

use serde_json::{Map, Value, json};
use svarog_media::generated::{Asked, GeneratorSpec, Output as Produced, ParamKind};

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
        .find(|found| found.folder == "scene-blender")
        .ok_or("exemple scene-blender absent")?;
    let manifest = found.manifest.map_err(|error| error.to_string())?;
    Ok((found.dir, manifest))
}

fn scene_spec(manifest: &Manifest) -> Result<&GeneratorSpec, Box<dyn StdError>> {
    Ok(manifest.generators.first().ok_or("aucun générateur")?)
}

/// La demande du contrat pour `frames` images en 64 × 36 dans `output`,
/// les valeurs par défaut remplacées par `values`.
fn request(values: &Value, output: &Path, frames: u32) -> Result<String, Box<dyn StdError>> {
    let (_, manifest) = example()?;
    let asked = Asked {
        values: values.as_object().cloned().unwrap_or_else(Map::new),
        duration: None,
    };
    let recipe = scene_spec(&manifest)?.recipe("scene-blender", &asked)?;
    Ok(json!({
        "svarog_generator": 1, "generator": "scene", "values": recipe.values,
        "output_dir": output, "output": "video_alpha", "duration": "1/10",
        "frame_rate": "30/1", "frames": frames, "width": 64, "height": 36,
    })
    .to_string())
}

/// Le chemin de `python3`, qu'un `PATH` vidé ne trouverait plus.
pub(super) fn python_path() -> Result<PathBuf, Box<dyn StdError>> {
    let said = Command::new("python3")
        .args(["-c", "import sys; print(sys.executable)"])
        .output()?;
    Ok(PathBuf::from(String::from_utf8(said.stdout)?.trim()))
}

/// Le lanceur de l'exemple, la demande `line` sur son entrée, Blender
/// cherché dans `blender` (la variable) et `path` (le `PATH`).
fn launched(line: &str, blender: Option<&Path>, path: &Path) -> Result<Output, Box<dyn StdError>> {
    let (dir, _) = example()?;
    let mut command = Command::new(python_path()?);
    command
        .arg("main.py")
        .current_dir(dir)
        .env("PATH", path)
        .env_remove("SVAROG_BLENDER")
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped());
    if let Some(blender) = blender {
        command.env("SVAROG_BLENDER", blender);
    }
    let mut child = command.spawn()?;
    child
        .stdin
        .take()
        .ok_or("entrée")?
        .write_all(format!("{line}\n").as_bytes())?;
    Ok(child.wait_with_output()?)
}

/// Les lignes JSON de la sortie du lanceur.
pub(super) fn said(output: &Output) -> Vec<Value> {
    String::from_utf8_lossy(&output.stdout)
        .lines()
        .filter_map(|line| serde_json::from_str(line).ok())
        .collect()
}

/// La raison de la ligne `error`, s'il y en a une.
pub(super) fn error_of(output: &Output) -> Option<String> {
    said(output)
        .iter()
        .find_map(|line| line.get("error").and_then(Value::as_str).map(str::to_owned))
}

#[test]
fn the_example_declares_one_scene_generator_with_its_settings() -> TestResult {
    let (_, manifest) = example()?;
    let spec = scene_spec(&manifest)?;
    assert_eq!(manifest.generators.len(), 1);
    assert_eq!(spec.id, "scene");
    assert_eq!(spec.output, Produced::VideoAlpha);
    let names: Vec<&str> = spec
        .params
        .iter()
        .map(|param| param.name.as_str())
        .collect();
    let expected = "scene frame_start frame_end text text_object camera_from_scene \
        camera_x camera_y camera_z target_x target_y target_z focal orbit \
        light_from_scene light_object light_color light_power engine samples transparent";
    assert_eq!(names, expected.split_whitespace().collect::<Vec<_>>());
    let scene = &spec.params[0].kind;
    assert_eq!(
        *scene,
        ParamKind::File {
            extensions: vec!["blend".into(), "py".into()]
        }
    );
    Ok(())
}

#[test]
fn a_missing_blender_is_said_in_plain_words() -> TestResult {
    if !python() {
        return Ok(());
    }
    let dir = scratch("sans-blender")?;
    let output = launched(&request(&json!({}), &dir, 3)?, None, &dir)?;
    assert!(!output.status.success());
    let reason = error_of(&output).ok_or("aucune ligne error")?;
    assert!(reason.starts_with("Blender introuvable"), "{reason}");
    assert!(
        reason.contains("SVAROG_BLENDER"),
        "le recours est nommé : {reason}"
    );
    std::fs::remove_dir_all(dir)?;
    Ok(())
}

#[test]
fn a_set_blender_path_that_leads_nowhere_is_named() -> TestResult {
    if !python() {
        return Ok(());
    }
    let dir = scratch("blender-faux-chemin")?;
    let nowhere = dir.join("blender-absent");
    let output = launched(&request(&json!({}), &dir, 3)?, Some(&nowhere), &dir)?;
    let reason = error_of(&output).ok_or("aucune ligne error")?;
    assert!(
        reason.contains(&nowhere.display().to_string()),
        "le chemin réglé est cité : {reason}"
    );
    std::fs::remove_dir_all(dir)?;
    Ok(())
}

/// LE CRITÈRE de SV-518, sur le paramètre `scene` de l'exemple : un script
/// de scène rangé sous le dossier du projet est gardé relatif à lui, si
/// bien que le projet déplacé garde sa clé, et Blender reçoit le chemin
/// du script dans le dossier où le projet est désormais.
#[test]
fn a_scene_beside_the_project_keeps_its_key_when_the_project_moves() -> TestResult {
    let root = scratch("scene-deplacee")?;
    let (first, second) = (root.join("avant"), root.join("apres"));
    for dir in [&first, &second] {
        std::fs::create_dir_all(dir.join("scenes"))?;
        std::fs::write(dir.join("scenes").join("decor.py"), "import bpy\n")?;
    }
    let (_, manifest) = example()?;
    let spec = scene_spec(&manifest)?;
    let script = first.join("scenes").join("decor.py");
    let asked = Asked {
        values: json!({ "scene": script.to_string_lossy() })
            .as_object()
            .cloned()
            .unwrap_or_default(),
        duration: None,
    };
    let recipe = spec.recipe("scene-blender", &asked)?.anchored(spec, &first);
    assert_eq!(recipe.values["scene"], json!("scenes/decor.py"));
    let before = recipe.key(spec, &manifest.version, &first)?;
    let after = recipe.key(spec, &manifest.version, &second)?;
    let moved = second.join("scenes").join("decor.py");
    let sent = recipe.resolved(spec, &second);
    std::fs::remove_dir_all(root)?;
    assert_eq!(before, after);
    assert_eq!(sent.values["scene"], json!(moved.to_string_lossy()));
    Ok(())
}
