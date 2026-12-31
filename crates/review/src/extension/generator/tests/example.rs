//! L'exemple `graphes` du dépôt (SV-512) : son manifeste se charge, et
//! chacun de ses trois générateurs rend pour de vrai, si `python3` et
//! pycairo sont là.

use std::error::Error as StdError;
use std::fs;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::time::Duration;

use svarog_media::generated::{Asked, GeneratorSpec};

use super::super::{Demand, generate};
use super::{TestResult, scratch};
use crate::extension::catalog::scan;

/// Vrai si `python3` et pycairo sont là : ce que l'exemple `graphes` exige.
fn cairo() -> bool {
    Command::new("python3")
        .args(["-c", "import cairo"])
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .status()
        .is_ok_and(|status| status.success())
}

/// Le dossier où le générateur `spec` de l'exemple a rendu 0,2 s en
/// 320 × 180, sous `root`.
async fn example_rendered(
    dir: &Path,
    command: &[String],
    spec: &GeneratorSpec,
    root: &Path,
) -> Result<PathBuf, Box<dyn StdError>> {
    let short = Asked {
        duration: Some("0.2".into()),
        ..Default::default()
    };
    let mut recipe = spec.recipe("graphes", &short)?;
    (recipe.width, recipe.height) = (320, 180);
    let output = root.join(&spec.id);
    fs::create_dir_all(&output)?;
    let demand = Demand {
        command: command.to_vec(),
        dir: dir.to_path_buf(),
        journal: root.join(format!("{}.log", spec.id)),
        recipe,
        output: output.clone(),
        limit: Duration::from_secs(60),
    };
    generate(demand, |_| {}).await?;
    Ok(output)
}

/// LE CRITÈRE : l'exemple `graphes` du dépôt se charge, et chacun de ses
/// trois générateurs rend pour de vrai ses images sur une recette courte.
#[tokio::test]
async fn the_example_renders_each_of_its_three_generators() -> TestResult {
    let examples = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../examples/extensions");
    let found = scan(&examples)
        .into_iter()
        .find(|found| found.folder == "graphes")
        .ok_or("exemple graphes absent")?;
    let manifest = found.manifest.map_err(|error| error.to_string())?;
    let ids: Vec<&str> = manifest
        .generators
        .iter()
        .map(|spec| spec.id.as_str())
        .collect();
    assert_eq!(ids, ["courbe", "barres", "enquete"]);
    if !cairo() {
        return Ok(());
    }
    let root = scratch("exemple")?;
    for spec in &manifest.generators {
        let output = example_rendered(&found.dir, &manifest.command, spec, &root).await?;
        let count = fs::read_dir(&output)?.count();
        assert_eq!(count, 6, "{} : 0,2 s à 30 i/s", spec.id);
        assert!(output.join("00006.png").is_file(), "{}", spec.id);
    }
    fs::remove_dir_all(root)?;
    Ok(())
}
