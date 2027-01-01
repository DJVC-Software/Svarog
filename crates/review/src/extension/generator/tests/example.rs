//! L'exemple `graphes` du dépôt (SV-512) : son manifeste se charge, et
//! chacun de ses trois générateurs rend pour de vrai, si `python3` et
//! pycairo sont là. Ce qu'il faut pour mener un exemple du dépôt sert
//! aussi au paquet `titres` (SV-535).

use std::error::Error as StdError;
use std::fs;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::time::Duration;

use svarog_media::generated::{Asked, GeneratorSpec};

use super::super::{Demand, generate};
use super::{TestResult, scratch};
use crate::extension::Manifest;
use crate::extension::catalog::scan;

/// Vrai si `python3` et pycairo sont là : ce que les exemples Python exigent.
pub(super) fn cairo() -> bool {
    Command::new("python3")
        .args(["-c", "import cairo"])
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .status()
        .is_ok_and(|status| status.success())
}

/// Un exemple d'extension du dépôt, chargé comme Réglages le charge.
pub(super) struct Example {
    pub(super) dir: PathBuf,
    pub(super) manifest: Manifest,
}

impl Example {
    /// L'exemple `name` de `examples/extensions`, son manifeste validé.
    pub(super) fn load(name: &str) -> Result<Self, Box<dyn StdError>> {
        let examples = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../examples/extensions");
        let found = scan(&examples)
            .into_iter()
            .find(|found| found.folder == name)
            .ok_or(format!("exemple {name} absent"))?;
        let manifest = found.manifest.map_err(|error| error.to_string())?;
        Ok(Self {
            dir: found.dir,
            manifest,
        })
    }

    /// Les identifiants de ses générateurs, dans l'ordre du manifeste.
    pub(super) fn ids(&self) -> Vec<&str> {
        let specs = self.manifest.generators.iter();
        specs.map(|spec| spec.id.as_str()).collect()
    }

    /// Le dossier où `spec` a rendu `seconds` en 320 × 180, sous `root`.
    pub(super) async fn rendered(
        &self,
        spec: &GeneratorSpec,
        seconds: &str,
        root: &Path,
    ) -> Result<PathBuf, Box<dyn StdError>> {
        let short = Asked {
            duration: Some(seconds.into()),
            ..Default::default()
        };
        let mut recipe = spec.recipe(&self.manifest.name, &short)?;
        (recipe.width, recipe.height) = (320, 180);
        let output = root.join(&spec.id);
        fs::create_dir_all(&output)?;
        let demand = Demand {
            command: self.manifest.command.clone(),
            dir: self.dir.clone(),
            journal: root.join(format!("{}.log", spec.id)),
            recipe,
            output: output.clone(),
            limit: Duration::from_secs(60),
        };
        generate(demand, |_| {}).await?;
        Ok(output)
    }
}

/// LE CRITÈRE : l'exemple `graphes` du dépôt se charge, et chacun de ses
/// trois générateurs rend pour de vrai ses images sur une recette courte.
#[tokio::test]
async fn the_example_renders_each_of_its_three_generators() -> TestResult {
    let example = Example::load("graphes")?;
    assert_eq!(example.ids(), ["courbe", "barres", "enquete"]);
    if !cairo() {
        return Ok(());
    }
    let root = scratch("exemple")?;
    for spec in &example.manifest.generators {
        let output = example.rendered(spec, "0.2", &root).await?;
        let count = fs::read_dir(&output)?.count();
        assert_eq!(count, 6, "{} : 0,2 s à 30 i/s", spec.id);
        assert!(output.join("00006.png").is_file(), "{}", spec.id);
    }
    fs::remove_dir_all(root)?;
    Ok(())
}
