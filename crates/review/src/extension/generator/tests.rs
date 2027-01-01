//! Les générateurs d'une extension : la section du manifeste jugée, le
//! générateur trouvé parmi les extensions activées, et une génération
//! menée contre un vrai processus Python — sa progression, son échec dit
//! en clair, sa borne, son arrêt quand on la lâche.
//!
//! Les épreuves qui lancent `python3` rendent `Ok(())` sans lui, comme
//! celles de ffmpeg : un poste sans Python n'a pas de générateur Python.

use std::error::Error as StdError;
use std::fs;
use std::path::{Path, PathBuf};

use svarog_media::generated::Output;

use super::{Host, HostError};
use crate::extension::catalog::scan;
use crate::extension::trust::Trust;
use crate::extension::{Manifest, ManifestError};

mod blender;
mod example;
mod running;
mod three;
mod titles;

type TestResult = Result<(), Box<dyn StdError>>;

const GENERATOR: &str = r##"
name = "graphes"
title = "Graphes"
version = "0.1.0"
command = ["python3", "main.py"]
provides = ["generator"]

[[generator]]
id = "courbe"
title = "Courbe animée"
output = "video_alpha"
duration = "3"

[[generator.param]]
name = "color"
kind = "color"
default = "#336699"
"##;

#[test]
fn a_generator_section_is_read_with_its_typed_params() -> Result<(), ManifestError> {
    let manifest = Manifest::parse(GENERATOR, "graphes")?;
    assert!(!manifest.tools, "un générateur ne fournit pas d'outils");
    let spec = manifest.generators.first().ok_or(ManifestError::Provides)?;
    assert_eq!(spec.id, "courbe");
    assert_eq!(spec.output, Output::VideoAlpha);
    assert_eq!(spec.params[0].default, serde_json::json!("#336699ff"));
    Ok(())
}

#[test]
fn a_generator_mixed_with_tools_is_refused_in_plain_words() {
    let mixed = GENERATOR.replace(r#"["generator"]"#, r#"["generator", "tools"]"#);
    let refused = Manifest::parse(&mixed, "graphes")
        .err()
        .map(|e| e.to_string());
    assert!(
        refused.is_some_and(|text| text.contains("ne se mêle à rien d'autre")),
        "le mélange est refusé"
    );
}

#[test]
fn a_generator_promised_without_its_section_is_refused() {
    let bare = GENERATOR.split("[[generator]]").next().unwrap_or_default();
    let refused = Manifest::parse(bare, "graphes")
        .err()
        .map(|e| e.to_string());
    assert_eq!(
        refused.as_deref(),
        Some("provides dit « generator » sans aucun [[generator]]")
    );
}

#[test]
fn a_bad_param_refuses_the_whole_manifest_naming_it() {
    let bad = GENERATOR.replace("kind = \"color\"", "kind = \"colour\"");
    let refused = Manifest::parse(&bad, "graphes")
        .err()
        .map(|e| e.to_string());
    assert!(
        refused.is_some_and(|text| text.contains("« courbe »") && text.contains("« color »")),
        "le générateur et le paramètre sont nommés"
    );
}

/// Un dossier d'essai neuf, sous le dossier temporaire du système.
fn scratch(name: &str) -> Result<PathBuf, Box<dyn StdError>> {
    let dir = std::env::temp_dir().join(format!("svarog-gen-{}-{name}", std::process::id()));
    if dir.exists() {
        fs::remove_dir_all(&dir)?;
    }
    fs::create_dir_all(&dir)?;
    Ok(dir)
}

/// L'extension `graphes` posée sous `root/extensions`, activée ou non.
fn installed(root: &Path, active: bool) -> Result<Host, Box<dyn StdError>> {
    let dir = root.join("extensions/graphes");
    fs::create_dir_all(&dir)?;
    fs::write(dir.join("extension.toml"), GENERATOR)?;
    let mut trust = Trust::default();
    for found in scan(&root.join("extensions")) {
        trust.set(&found, active);
    }
    fs::write(root.join("extensions.json"), trust.write()?)?;
    Ok(Host::new(
        root.join("extensions"),
        root.join("extensions.json"),
        root.join("journaux"),
    ))
}

#[test]
fn an_installed_generator_is_offered_only_once_activated() -> TestResult {
    let root = scratch("host")?;
    let inactive = installed(&root, false)?;
    assert_eq!(
        inactive.offer("graphes", "courbe").err(),
        Some(HostError::Inactive("graphes".into()))
    );
    let active = installed(&root, true)?;
    let offered = active.offer("graphes", "courbe")?;
    assert_eq!(offered.version, "0.1.0");
    assert_eq!(
        active.offer("graphes", "barres").err(),
        Some(HostError::NoGenerator {
            extension: "graphes".into(),
            generator: "barres".into()
        })
    );
    assert_eq!(
        active.offer("absente", "courbe").err(),
        Some(HostError::Missing("absente".into()))
    );
    fs::remove_dir_all(root)?;
    Ok(())
}
