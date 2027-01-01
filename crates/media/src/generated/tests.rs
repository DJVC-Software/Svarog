//! Le jugement d'un générateur et de ses valeurs, et la clé d'une recette.

use std::error::Error as StdError;
use std::fs;

use serde_json::{Value, json};

use super::*;

type TestResult = Result<(), Box<dyn StdError>>;

/// Un générateur de courbe, tel qu'un manifeste l'écrirait.
fn written() -> Value {
    json!({
        "id": "courbe",
        "title": "Courbe animée",
        "output": "video_alpha",
        "duration": "4",
        "frame_rate": "25",
        "width": 640,
        "height": 360,
        "param": [
            {"name": "title", "kind": "text", "default": "Prix", "max_length": 20},
            {"name": "color", "kind": "color", "default": "#E4572E"},
            {"name": "points", "kind": "number", "min": 2, "max": 50, "step": 1, "default": 12},
            {"name": "grid", "kind": "bool", "group": "Axes"},
            {"name": "style", "kind": "choice", "choices": ["ligne", "aire"]},
            {"name": "data", "kind": "file", "extensions": ["csv"]}
        ]
    })
}

fn spec_of(value: Value) -> Result<GeneratorSpec, String> {
    let written: WrittenGenerator =
        serde_json::from_value(value).map_err(|error| error.to_string())?;
    written.judged()
}

fn spec() -> Result<GeneratorSpec, Box<dyn StdError>> {
    Ok(spec_of(written())?)
}

fn asked(values: Value) -> Asked {
    Asked {
        values: match values {
            Value::Object(values) => values,
            _ => serde_json::Map::new(),
        },
        duration: None,
    }
}

#[test]
fn a_generator_takes_its_defaults_each_under_one_writing() -> TestResult {
    let recipe = spec()?.recipe("graphes", &Asked::default())?;
    assert_eq!(recipe.values["color"], json!("#e4572eff"));
    assert_eq!(recipe.values["points"], json!(12));
    assert_eq!(recipe.values["grid"], json!(false));
    assert_eq!(recipe.values["style"], json!("ligne"));
    assert_eq!(recipe.values["data"], Value::Null);
    assert_eq!(recipe.duration.to_string(), "00:00:04.000");
    assert_eq!((recipe.width, recipe.height), (640, 360));
    Ok(())
}

#[test]
fn an_unknown_kind_is_refused_with_the_param_named() {
    let mut value = written();
    value["param"][0]["kind"] = json!("slider");
    let error = spec_of(value).err().unwrap_or_default();
    assert!(error.contains("« title »"), "{error}");
    assert!(error.contains("slider"), "{error}");
}

#[test]
fn a_field_of_another_kind_is_refused() {
    let mut value = written();
    value["param"][0]["min"] = json!(1);
    let error = spec_of(value).err().unwrap_or_default();
    assert!(error.contains("min ne sert qu'au genre number"), "{error}");
}

#[test]
fn a_default_out_of_bounds_is_refused_at_load() {
    let mut value = written();
    value["param"][2]["default"] = json!(51);
    assert!(spec_of(value).is_err());
}

#[test]
fn a_file_with_a_default_is_refused() {
    let mut value = written();
    value["param"][5]["default"] = json!("/tmp/a.csv");
    let error = spec_of(value).err().unwrap_or_default();
    assert!(error.contains("pas de valeur par défaut"), "{error}");
}

#[test]
fn a_param_declared_twice_is_refused() {
    let mut value = written();
    value["param"][1]["name"] = json!("title");
    let error = spec_of(value).err().unwrap_or_default();
    assert!(error.contains("deux fois"), "{error}");
}

#[test]
fn an_unknown_output_is_refused() {
    let mut value = written();
    value["output"] = json!("hologram");
    assert!(spec_of(value).is_err());
}

#[test]
fn a_value_out_of_bounds_names_its_param() -> TestResult {
    let refused = spec()?.recipe("graphes", &asked(json!({"points": 80})));
    let error = refused.err().ok_or("80 aurait dû être refusé")?;
    assert_eq!(error.param, "points");
    assert!(error.reason.contains("80"), "{}", error.reason);
    Ok(())
}

#[test]
fn a_value_off_the_step_is_refused() -> TestResult {
    let refused = spec()?.recipe("graphes", &asked(json!({"points": 3.5})));
    assert_eq!(
        refused.err().map(|error| error.param),
        Some("points".into())
    );
    Ok(())
}

#[test]
fn an_unknown_param_is_refused() -> TestResult {
    let refused = spec()?.recipe("graphes", &asked(json!({"colour": "#000000"})));
    assert_eq!(
        refused.err().map(|error| error.param),
        Some("colour".into())
    );
    Ok(())
}

#[test]
fn a_duration_beyond_ten_minutes_is_refused() -> TestResult {
    let long = Asked {
        duration: Some("601".into()),
        ..Asked::default()
    };
    let refused = spec()?.recipe("graphes", &long);
    assert_eq!(
        refused.err().map(|error| error.param),
        Some("duration".into())
    );
    Ok(())
}

#[test]
fn retuning_keeps_the_values_it_is_not_given() -> TestResult {
    let spec = spec()?;
    let first = spec.recipe("graphes", &asked(json!({"title": "Loyers"})))?;
    let second = spec.retune(&first, &asked(json!({"points": 20})))?;
    assert_eq!(second.values["title"], json!("Loyers"));
    assert_eq!(second.values["points"], json!(20));
    Ok(())
}

#[test]
fn the_same_recipe_has_the_same_key_and_a_change_another() -> TestResult {
    let spec = spec()?;
    let recipe = spec.recipe("graphes", &Asked::default())?;
    let again = spec.recipe("graphes", &asked(json!({"color": "#e4572e"})))?;
    assert_eq!(
        recipe.key(&spec, "0.1.0", &std::env::temp_dir())?,
        again.key(&spec, "0.1.0", &std::env::temp_dir())?
    );
    let other = spec.recipe("graphes", &asked(json!({"title": "Loyers"})))?;
    assert_ne!(
        recipe.key(&spec, "0.1.0", &std::env::temp_dir())?,
        other.key(&spec, "0.1.0", &std::env::temp_dir())?
    );
    assert_ne!(
        recipe.key(&spec, "0.1.0", &std::env::temp_dir())?,
        recipe.key(&spec, "0.2.0", &std::env::temp_dir())?
    );
    Ok(())
}

#[test]
fn the_key_follows_the_content_of_an_input_file() -> TestResult {
    let dir = std::env::temp_dir().join(format!("svarog-key-{}", std::process::id()));
    fs::create_dir_all(&dir)?;
    let data = dir.join("prix.csv");
    fs::write(&data, "1,2\n")?;
    let spec = spec()?;
    let path = data.to_string_lossy().into_owned();
    let recipe = spec.recipe("graphes", &asked(json!({"data": path})))?;
    let before = recipe.key(&spec, "0.1.0", &dir)?;
    fs::write(&data, "1,3\n")?;
    let after = recipe.key(&spec, "0.1.0", &dir)?;
    fs::remove_dir_all(&dir)?;
    assert_ne!(before, after);
    Ok(())
}

#[test]
fn a_file_under_the_project_folder_is_written_relative_with_slashes() -> TestResult {
    let dir = std::env::temp_dir().join("projet");
    let data = dir.join("donnees").join("prix.csv");
    let spec = spec()?;
    let path = data.to_string_lossy().into_owned();
    let recipe = spec.recipe("graphes", &asked(json!({"data": path})))?;
    let anchored = recipe.anchored(&spec, &dir);
    assert_eq!(anchored.values["data"], json!("donnees/prix.csv"));
    assert_eq!(anchored.resolved(&spec, &dir).values["data"], json!(path));
    Ok(())
}

/// Le relatif écrit se rejoint nom par nom : ses séparateurs ne passent
/// pas dans le chemin que le générateur reçoit (les `/` sous Windows).
#[test]
fn a_relative_file_resolves_to_the_native_path_of_its_names() -> TestResult {
    let dir = std::env::temp_dir().join("projet");
    let spec = spec()?;
    let recipe = spec.recipe("graphes", &asked(json!({"data": "donnees//./prix.csv"})))?;
    let native = dir.join("donnees").join("prix.csv");
    assert_eq!(
        recipe.resolved(&spec, &dir).values["data"],
        json!(native.to_string_lossy())
    );
    Ok(())
}

#[test]
fn a_file_outside_the_project_folder_stays_absolute() -> TestResult {
    let dir = std::env::temp_dir().join("projet");
    let data = std::env::temp_dir().join("ailleurs").join("prix.csv");
    let spec = spec()?;
    let path = data.to_string_lossy().into_owned();
    let recipe = spec.recipe("graphes", &asked(json!({"data": path})))?;
    assert_eq!(recipe.anchored(&spec, &dir).values["data"], json!(path));
    Ok(())
}

#[test]
fn a_relative_file_that_climbs_out_of_the_project_is_refused() -> TestResult {
    let spec = spec()?;
    let refused = spec.recipe("graphes", &asked(json!({"data": "../prix.csv"})));
    assert_eq!(refused.map_err(|error| error.param), Err("data".to_owned()));
    let kept = spec.recipe("graphes", &asked(json!({"data": "donnees/prix.csv"})))?;
    assert_eq!(kept.values["data"], json!("donnees/prix.csv"));
    Ok(())
}

#[test]
fn a_moved_project_keeps_the_key_of_a_relative_input_file() -> TestResult {
    let root = std::env::temp_dir().join(format!("svarog-deplace-{}", std::process::id()));
    let (first, second) = (root.join("avant"), root.join("apres"));
    for dir in [&first, &second] {
        fs::create_dir_all(dir)?;
        fs::write(dir.join("prix.csv"), "1,2\n")?;
    }
    let spec = spec()?;
    let path = first.join("prix.csv").to_string_lossy().into_owned();
    let recipe = spec
        .recipe("graphes", &asked(json!({"data": path})))?
        .anchored(&spec, &first);
    let before = recipe.key(&spec, "0.1.0", &first)?;
    let after = recipe.key(&spec, "0.1.0", &second)?;
    fs::remove_dir_all(&root)?;
    assert_eq!(before, after);
    Ok(())
}
