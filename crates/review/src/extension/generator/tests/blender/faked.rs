//! Le lanceur devant un faux Blender : un script exécutable qui note ses
//! arguments, écrit ce que le vrai écrit, et sort comme on le lui dit.

use std::error::Error as StdError;
use std::fs;
use std::os::unix::fs::PermissionsExt;
use std::path::{Path, PathBuf};

use serde_json::{Value, json};

use super::super::running::python;
use super::super::{TestResult, scratch};
use super::{error_of, example, launched, python_path, request, said};

/// Un faux Blender dans `dir` : il note ses arguments dans `dir/argv.json`,
/// écrit `lines` sur sa sortie, puis sort avec `code`.
fn fake(dir: &Path, lines: &[String], code: i32) -> Result<PathBuf, Box<dyn StdError>> {
    let script = format!(
        "#!{}\nimport json, sys\njson.dump(sys.argv[1:], open({:?}, 'w'))\n\
         for line in {}:\n    print(line, flush=True)\nsys.exit({code})\n",
        python_path()?.display(),
        dir.join("argv.json").display().to_string(),
        serde_json::to_string(lines)?,
    );
    let path = dir.join("blender");
    fs::write(&path, script)?;
    fs::set_permissions(&path, fs::Permissions::from_mode(0o755))?;
    Ok(path)
}

/// Ce que Blender écrit en rendant `frames` images dans `dir` : du bruit,
/// et un « Saved » par image.
fn rendering(dir: &Path, frames: u32) -> Vec<String> {
    let mut lines = vec!["Blender 5.3.1".to_owned()];
    for index in 1..=frames {
        lines.push(format!("Fra:{index} Mem:12.00M | Rendering 8 / 16 samples"));
        lines.push(format!(
            "00:01.{index:03}  render | Saved: '{}'",
            dir.join(format!("{index:05}.png")).display()
        ));
    }
    lines
}

fn argv(dir: &Path) -> Result<Vec<String>, Box<dyn StdError>> {
    Ok(serde_json::from_str(&fs::read_to_string(
        dir.join("argv.json"),
    )?)?)
}

/// LE CRITÈRE : Blender est lancé sans fenêtre, sur le .blend choisi, avec
/// `scene.py` et les réglages en JSON après `--`.
#[test]
fn blender_is_launched_in_background_on_the_chosen_blend() -> TestResult {
    if !python() {
        return Ok(());
    }
    let dir = scratch("faux-blend")?;
    let blend = dir.join("décor.blend");
    fs::write(&blend, "")?;
    let blender = fake(&dir, &rendering(&dir, 3), 0)?;
    let line = request(&json!({"scene": blend, "text": "Titre"}), &dir, 3)?;
    let output = launched(&line, Some(&blender), &dir)?;
    assert!(output.status.success(), "{:?}", said(&output));
    let args = argv(&dir)?;
    let (here, _) = example()?;
    let scene_py = here.canonicalize()?.join("scene.py").display().to_string();
    let expected = [
        "-b",
        "--factory-startup",
        "-Y",
        "--python-exit-code",
        "1",
        &blend.display().to_string(),
        "--python",
        &scene_py,
        "--",
    ];
    assert_eq!(args[..expected.len()], expected);
    let settings: Value = serde_json::from_str(args.last().ok_or("aucun réglage")?)?;
    assert_eq!(settings["values"]["text"], "Titre");
    assert_eq!(settings["frames"], 3);
    assert_eq!(settings["fps"], json!([30, 1]));
    assert_eq!(
        settings["script"],
        Value::Null,
        "un .blend se charge, il ne s'exécute pas"
    );
    fs::remove_dir_all(dir)?;
    Ok(())
}

#[test]
fn a_scene_script_is_handed_to_scene_py_not_loaded_as_a_file() -> TestResult {
    if !python() {
        return Ok(());
    }
    let dir = scratch("faux-script")?;
    let script = dir.join("ma_scene.py");
    fs::write(&script, "")?;
    let blender = fake(&dir, &rendering(&dir, 1), 0)?;
    let output = launched(
        &request(&json!({"scene": script}), &dir, 1)?,
        Some(&blender),
        &dir,
    )?;
    assert!(output.status.success(), "{:?}", said(&output));
    let args = argv(&dir)?;
    assert_eq!(args[5], "--python", "aucun fichier chargé avant le script");
    let settings: Value = serde_json::from_str(args.last().ok_or("aucun réglage")?)?;
    assert_eq!(settings["script"], json!(script));
    fs::remove_dir_all(dir)?;
    Ok(())
}

#[test]
fn each_image_blender_saves_is_a_progress_line() -> TestResult {
    if !python() {
        return Ok(());
    }
    let dir = scratch("faux-progression")?;
    let blender = fake(&dir, &rendering(&dir, 4), 0)?;
    let output = launched(&request(&json!({}), &dir, 4)?, Some(&blender), &dir)?;
    let progress: Vec<f64> = said(&output)
        .iter()
        .filter_map(|line| line.get("progress").and_then(Value::as_f64))
        .collect();
    assert_eq!(
        progress,
        [0.25, 0.5, 0.75, 1.0],
        "le bruit « Fra: » ne compte pas"
    );
    fs::remove_dir_all(dir)?;
    Ok(())
}

#[test]
fn a_refusal_from_the_scene_is_relayed_in_plain_words() -> TestResult {
    if !python() {
        return Ok(());
    }
    let dir = scratch("faux-refus")?;
    let lines = ["SVAROG-ERROR la scène n'a pas de caméra".to_owned()];
    let blender = fake(&dir, &lines, 1)?;
    let output = launched(&request(&json!({}), &dir, 2)?, Some(&blender), &dir)?;
    assert!(!output.status.success());
    assert_eq!(
        error_of(&output).as_deref(),
        Some("la scène n'a pas de caméra")
    );
    fs::remove_dir_all(dir)?;
    Ok(())
}

#[test]
fn a_blender_failure_is_told_by_its_last_error_not_its_goodbye() -> TestResult {
    if !python() {
        return Ok(());
    }
    let dir = scratch("faux-trace")?;
    let lines = [
        "Traceback (most recent call last):".to_owned(),
        "NameError: name 'cube' is not defined".to_owned(),
        "Error: script failed, file: 'scene.py', exiting.".to_owned(),
        "Blender quit".to_owned(),
    ];
    let blender = fake(&dir, &lines, 1)?;
    let output = launched(&request(&json!({}), &dir, 2)?, Some(&blender), &dir)?;
    let reason = error_of(&output).ok_or("aucune ligne error")?;
    assert!(
        reason.contains("NameError: name 'cube' is not defined"),
        "{reason}"
    );
    fs::remove_dir_all(dir)?;
    Ok(())
}

#[test]
fn fewer_images_than_asked_is_a_failure() -> TestResult {
    if !python() {
        return Ok(());
    }
    let dir = scratch("faux-court")?;
    let blender = fake(&dir, &rendering(&dir, 2), 0)?;
    let output = launched(&request(&json!({}), &dir, 5)?, Some(&blender), &dir)?;
    assert!(!output.status.success());
    let reason = error_of(&output).ok_or("aucune ligne error")?;
    assert!(reason.contains("2 images sur 5"), "{reason}");
    fs::remove_dir_all(dir)?;
    Ok(())
}
