//! Les fichiers du paquet : un chemin relatif fait de segments simples,
//! résolu sous le dossier de l'extension et jamais hors de lui ; `arnndn`
//! admis seulement avec lui.

use std::collections::BTreeMap;
use std::error::Error as StdError;
use std::fs;
use std::path::PathBuf;

use serde_json::{Value, json};

use super::{FileError, shaped};
use crate::effect_book::EffectDef;

type TestResult = Result<(), Box<dyn StdError>>;

/// Un débruitage dont le modèle est `path` et le filtre `filter`.
fn denoise(path: &str, filter: &Value) -> Value {
    json!({
        "id": "debruitage", "title": "Débruitage", "kind": "audio",
        "params": [
            {"name": "model", "title": "Modèle", "type": "file", "default": "parole",
             "options": [{"id": "parole", "title": "Parole", "path": path}]},
            {"name": "mix", "title": "Mélange", "type": "number",
             "min": 0, "max": 100, "default": 100, "scale": 100},
        ],
        "filters": [filter],
    })
}

/// Le débruitage au filtre `arnndn` qu'on attend.
fn fine(path: &str) -> Result<EffectDef, serde_json::Error> {
    let filter = json!({"name": "arnndn", "options": {"model": "{model}", "mix": "{mix}"}});
    serde_json::from_value(denoise(path, &filter))
}

/// Le refus de la définition au filtre `filter`, en texte.
fn refusal(filter: &Value) -> String {
    serde_json::from_value::<EffectDef>(denoise("modeles/sh.rnnn", filter))
        .map_or_else(|error| error.to_string(), |_| "acceptée".to_owned())
}

/// Un dossier d'extension neuf, qui porte `modeles/sh.rnnn`.
fn package(name: &str) -> Result<PathBuf, Box<dyn StdError>> {
    let dir = std::env::temp_dir().join(format!("svarog-paquet-{name}-{}", std::process::id()));
    // Absent au premier passage : rien à retirer n'est pas un échec.
    let _ = fs::remove_dir_all(&dir);
    fs::create_dir_all(dir.join("modeles"))?;
    fs::write(
        dir.join("modeles").join("sh.rnnn"),
        "rnnoise-nu model file version 1\n",
    )?;
    Ok(dir)
}

#[test]
fn a_package_path_is_relative_and_made_of_plain_segments() {
    assert!(shaped("modeles/sh.rnnn"));
    assert!(shaped("bd.rnnn"));
    for path in [
        "",
        "../x.rnnn",
        "modeles/../../x",
        "/etc/passwd",
        "C:/x",
        "a\\b",
        ".cache/x",
        "a//b",
        "a/",
        "Modeles/x",
        "a b",
    ] {
        assert!(!shaped(path), "{path:?}");
    }
}

#[test]
fn a_file_parameter_whose_path_leaves_the_package_is_refused() {
    for path in ["../autre/x.rnnn", "/etc/passwd", "C:/x.rnnn"] {
        let said = fine(path).map_or_else(|error| error.to_string(), |_| "acceptée".into());
        assert!(said.contains("relatif au paquet"), "{path}: {said}");
    }
}

#[test]
fn arnndn_is_admitted_only_with_its_model_filled_by_a_file_parameter() {
    for filter in [
        json!({"name": "arnndn", "options": {"mix": "{mix}"}}),
        json!({"name": "arnndn", "options": {"model": "/etc/passwd"}}),
        json!({"name": "arnndn", "options": {"model": "x{model}"}}),
        json!({"name": "arnndn", "options": {"model": "{model}", "m": "/etc/passwd"}}),
        json!({"name": "volume", "options": {"volume": "{model}"}}),
    ] {
        let said = refusal(&filter);
        assert!(
            said.contains("un paramètre `file` remplit seul"),
            "{filter}: {said}"
        );
    }
}

#[test]
fn a_rooted_file_is_written_as_its_absolute_path_in_the_package() -> TestResult {
    let dir = package("resolu")?;
    let rooted = fine("modeles/sh.rnnn")?.rooted(&dir)?;
    let chain = rooted.chain(&BTreeMap::new());
    let model = fs::canonicalize(dir.join("modeles").join("sh.rnnn"))?;
    let options = vec![
        ("mix".to_owned(), "1.00".to_owned()),
        ("model".to_owned(), model.to_string_lossy().into_owned()),
    ];
    assert_eq!(chain, vec![("arnndn".to_owned(), options)]);
    Ok(())
}

#[test]
fn an_effect_never_rooted_is_not_rendered() -> TestResult {
    assert!(fine("modeles/sh.rnnn")?.chain(&BTreeMap::new()).is_empty());
    Ok(())
}

#[test]
fn a_missing_file_is_refused_when_the_package_is_read() -> TestResult {
    let dir = package("absent")?;
    let said = fine("modeles/bd.rnnn")?.rooted(&dir);
    assert_eq!(said, Err(FileError::Missing("modeles/bd.rnnn".into())));
    let folder = fine("modeles")?.rooted(&dir);
    assert_eq!(folder, Err(FileError::Missing("modeles".into())));
    Ok(())
}

#[cfg(unix)]
#[test]
fn a_link_that_leads_out_of_the_package_is_refused() -> TestResult {
    let dir = package("lien")?;
    let outside = dir.with_extension("dehors");
    fs::write(&outside, "secret")?;
    std::os::unix::fs::symlink(&outside, dir.join("modeles").join("fuite.rnnn"))?;
    let said = fine("modeles/fuite.rnnn")?.rooted(&dir);
    assert_eq!(said, Err(FileError::Outside("modeles/fuite.rnnn".into())));
    Ok(())
}
