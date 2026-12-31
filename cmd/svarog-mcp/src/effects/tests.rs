//! Le livre des effets lu au démarrage : seules les extensions actives,
//! sous l'empreinte de leur manifeste, y rangent leurs effets.

use std::error::Error as StdError;
use std::fs;
use std::path::PathBuf;

use svarog_review::{Trust, scan};
use svarog_timeline::{EffectToken, ExtensionEffect};

use super::{DIR, TRUST, book};

type TestResult = Result<(), Box<dyn StdError>>;

/// Le manifeste de l'exemple Rétro, celui que le dépôt livre.
const RETRO: &str = include_str!("../../../../examples/extensions/retro/extension.toml");

/// Un répertoire de données qui porte l'extension Rétro.
fn data(name: &str) -> Result<PathBuf, Box<dyn StdError>> {
    let dir = std::env::temp_dir().join(format!("svarog-effets-{name}-{}", std::process::id()));
    // Absent au premier passage : rien à retirer n'est pas un échec.
    let _ = fs::remove_dir_all(&dir);
    fs::create_dir_all(dir.join(DIR).join("retro"))?;
    fs::write(dir.join(DIR).join("retro").join("extension.toml"), RETRO)?;
    Ok(dir)
}

/// Le grain de Rétro, sans valeur.
fn grain() -> Result<ExtensionEffect, Box<dyn StdError>> {
    Ok(ExtensionEffect {
        extension: EffectToken::new("retro")?,
        effect: EffectToken::new("grain")?,
        enabled: true,
        values: std::collections::BTreeMap::new(),
    })
}

#[test]
fn an_active_extension_puts_its_effects_in_the_book() -> TestResult {
    let dir = data("actif")?;
    let mut trust = Trust::default();
    for found in scan(&dir.join(DIR)) {
        trust.set(&found, true);
    }
    fs::write(dir.join(TRUST), trust.write()?)?;
    assert!(book(&dir).find(&grain()?).is_some());
    Ok(())
}

#[test]
fn an_extension_not_activated_or_modified_since_brings_nothing() -> TestResult {
    let dir = data("inactif")?;
    assert!(book(&dir).find(&grain()?).is_none(), "jamais activée");
    let mut trust = Trust::default();
    for found in scan(&dir.join(DIR)) {
        trust.set(&found, true);
    }
    fs::write(dir.join(TRUST), trust.write()?)?;
    let manifest = dir.join(DIR).join("retro").join("extension.toml");
    fs::write(&manifest, format!("{RETRO}\n# modifié\n"))?;
    assert!(book(&dir).find(&grain()?).is_none(), "modifiée depuis");
    Ok(())
}
