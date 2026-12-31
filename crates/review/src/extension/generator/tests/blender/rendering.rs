//! L'exemple `scene-blender` devant le vrai Blender : la démonstration, un
//! script de scène, un .blend fait à la volée, et l'annulation qui arrête
//! Blender.
//!
//! **Ces épreuves exigent Blender.** Sans lui, elles le disent sur la
//! sortie d'erreur et rendent `Ok(())`, comme celles de ffmpeg ; sous
//! `SVAROG_REQUIRE_BLENDER`, leur saut est un échec. Aucun .blend n'est
//! dans le dépôt : celui qu'une épreuve rend, Blender l'écrit d'abord.

use std::error::Error as StdError;
use std::fs;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::time::Duration;

use serde_json::{Map, Value, json};
use svarog_media::generated::Asked;

use super::super::super::{Demand, generate};
use super::super::running::ended;
use super::super::{TestResult, scratch};
use super::{example, scene_spec};

/// Vrai si Blender répond ; sans lui, faux, ou l'échec qu'exige
/// `SVAROG_REQUIRE_BLENDER`.
#[expect(
    clippy::print_stderr,
    reason = "une épreuve non jouée se dit au lecteur du journal de test, qui n'a que stderr"
)]
fn blender(test: &str) -> Result<bool, Box<dyn StdError>> {
    let program = std::env::var_os("SVAROG_BLENDER").unwrap_or_else(|| "blender".into());
    let answers = Command::new(program)
        .arg("--version")
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .status()
        .is_ok_and(|status| status.success());
    if answers {
        return Ok(true);
    }
    if std::env::var_os("SVAROG_REQUIRE_BLENDER").is_some() {
        return Err(format!("{test} : Blender absent, et SVAROG_REQUIRE_BLENDER est posée").into());
    }
    eprintln!("{test} : sautée, Blender absent");
    Ok(false)
}

/// Une génération de `duration` secondes en 320 × 180 sous `root`.
fn demand(root: &Path, values: &Value, duration: &str) -> Result<Demand, Box<dyn StdError>> {
    let (dir, manifest) = example()?;
    let asked = Asked {
        values: values.as_object().cloned().unwrap_or_else(Map::new),
        duration: Some(duration.into()),
    };
    let mut recipe = scene_spec(&manifest)?.recipe("scene-blender", &asked)?;
    (recipe.width, recipe.height) = (320, 180);
    let output = root.join("images");
    fs::create_dir_all(&output)?;
    Ok(Demand {
        command: manifest.command.clone(),
        dir,
        journal: root.join("journal.log"),
        recipe,
        output,
        limit: Duration::from_secs(300),
    })
}

/// Les images rendues, par nom.
fn images(dir: &Path) -> Result<Vec<PathBuf>, Box<dyn StdError>> {
    let mut found: Vec<PathBuf> = fs::read_dir(dir)?
        .map(|entry| entry.map(|entry| entry.path()))
        .collect::<Result<_, _>>()?;
    found.sort();
    Ok(found)
}

/// La couche alpha du pixel en haut à gauche de `png`, s'il en a une.
fn corner_alpha(png: &Path) -> Result<Option<u8>, Box<dyn StdError>> {
    let mut reader =
        png::Decoder::new(std::io::BufReader::new(fs::File::open(png)?)).read_info()?;
    let mut pixels = vec![0; reader.output_buffer_size().ok_or("taille")?];
    let info = reader.next_frame(&mut pixels)?;
    Ok((info.color_type == png::ColorType::Rgba).then(|| pixels[3]))
}

/// LE CRITÈRE : la démonstration se rend en Eevee, fond transparent, une
/// image par image du média, et sa caméra tourne.
#[tokio::test]
async fn the_demo_scene_renders_transparent_frames_in_eevee() -> TestResult {
    if !blender("the_demo_scene_renders_transparent_frames_in_eevee")? {
        return Ok(());
    }
    let root = scratch("blender-demo")?;
    let demand = demand(
        &root,
        &json!({"transparent": true, "engine": "eevee"}),
        "0.2",
    )?;
    let output = demand.output.clone();
    generate(demand, |_| {}).await?;
    let rendered = images(&output)?;
    assert_eq!(rendered.len(), 6, "0,2 s à 30 i/s");
    assert_eq!(
        corner_alpha(&rendered[0])?,
        Some(0),
        "le ciel est transparent"
    );
    assert_ne!(
        fs::read(&rendered[0])?,
        fs::read(&rendered[5])?,
        "la caméra tourne"
    );
    fs::remove_dir_all(root)?;
    Ok(())
}

/// Un script de scène de l'utilisateur, dans une scène vide.
const SCRIPT: &str = r#"
import bpy
bpy.ops.mesh.primitive_cube_add(size=2)
bpy.ops.object.light_add(type="SUN", location=(2, -2, 5))
bpy.ops.object.text_add(location=(0, 0, 1.5))
"#;

#[tokio::test]
async fn a_user_scene_script_is_rendered_with_the_recipe_text() -> TestResult {
    if !blender("a_user_scene_script_is_rendered_with_the_recipe_text")? {
        return Ok(());
    }
    let root = scratch("blender-script")?;
    let script = root.join("scene_utilisateur.py");
    fs::write(&script, SCRIPT)?;
    let values = json!({"scene": script, "text": "Script", "light_power": 4, "transparent": false});
    let demand = demand(&root, &values, "0.1")?;
    let output = demand.output.clone();
    generate(demand, |_| {}).await?;
    let rendered = images(&output)?;
    assert_eq!(rendered.len(), 3);
    assert_eq!(
        corner_alpha(&rendered[0])?,
        None,
        "fond opaque : pas d'alpha"
    );
    fs::remove_dir_all(root)?;
    Ok(())
}

/// LE CRITÈRE : un .blend se rend avec sa propre caméra et sa lumière quand
/// la recette dit de les garder. Blender écrit d'abord sa scène d'usine.
#[tokio::test]
async fn a_blend_file_renders_with_its_own_camera_and_light() -> TestResult {
    if !blender("a_blend_file_renders_with_its_own_camera_and_light")? {
        return Ok(());
    }
    let root = scratch("blender-blend")?;
    let blend = root.join("usine.blend");
    let save = format!("import bpy; bpy.ops.wm.save_as_mainfile(filepath={blend:?})");
    let program = std::env::var_os("SVAROG_BLENDER").unwrap_or_else(|| "blender".into());
    let made = Command::new(program)
        .args(["-b", "--factory-startup", "--python-expr", &save])
        .stdout(Stdio::null())
        .status()?;
    assert!(made.success() && blend.is_file(), "le .blend est écrit");
    let values = json!({"scene": blend, "text": "", "camera_from_scene": true,
                        "light_from_scene": true});
    let demand = demand(&root, &values, "0.1")?;
    let output = demand.output.clone();
    generate(demand, |_| {}).await?;
    assert_eq!(images(&output)?.len(), 3);
    fs::remove_dir_all(root)?;
    Ok(())
}

/// LE CRITÈRE : lâcher la génération tue le lanceur, et Blender avec lui.
#[tokio::test]
async fn a_cancelled_generation_leaves_no_blender_behind() -> TestResult {
    if !blender("a_cancelled_generation_leaves_no_blender_behind")? {
        return Ok(());
    }
    let root = scratch("blender-annule")?;
    let demand = demand(&root, &json!({}), "60")?;
    let (journal, output) = (demand.journal.clone(), demand.output.clone());
    let task = tokio::spawn(generate(demand, |_| {}));
    let mut pid = None;
    for _ in 0..600 {
        // Blender est lancé et rend : sa première image est écrite.
        let rendering = output.join("00001.png").is_file();
        let journal = fs::read_to_string(&journal).unwrap_or_default();
        pid = journal
            .split("(pid ")
            .nth(1)
            .and_then(|rest| rest.split(')').next())
            .map(str::to_owned);
        if pid.is_some() && rendering {
            break;
        }
        tokio::time::sleep(Duration::from_millis(100)).await;
    }
    let pid = pid.ok_or("Blender n'a jamais été lancé")?;
    task.abort();
    assert!(task.await.is_err_and(|error| error.is_cancelled()));
    assert!(ended(&pid).await, "Blender {pid} survit à son lanceur");
    fs::remove_dir_all(root)?;
    Ok(())
}
