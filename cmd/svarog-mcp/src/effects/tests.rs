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
/// Le manifeste du paquet Transitions+ (SV-552).
const PLUS: &str = include_str!("../../../../examples/extensions/transitions-plus/extension.toml");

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

/// Le dossier du paquet « Voix nette », dans les exemples du dépôt.
const VOICE: &str = concat!(
    env!("CARGO_MANIFEST_DIR"),
    "/../../examples/extensions/voix-nette"
);

/// Un répertoire de données qui porte le paquet « Voix nette », activé ;
/// et le dossier du paquet.
fn voice_data() -> Result<(PathBuf, PathBuf), Box<dyn StdError>> {
    let dir = std::env::temp_dir().join(format!("svarog-effets-voix-{}", std::process::id()));
    // Absent au premier passage : rien à retirer n'est pas un échec.
    let _ = fs::remove_dir_all(&dir);
    let into = dir.join(DIR).join("voix-nette");
    fs::create_dir_all(into.join("modeles"))?;
    for file in [
        "extension.toml",
        "README.md",
        "modeles/sh.rnnn",
        "modeles/bd.rnnn",
        "modeles/lq.rnnn",
    ] {
        fs::copy(std::path::Path::new(VOICE).join(file), into.join(file))?;
    }
    let mut trust = Trust::default();
    for found in scan(&dir.join(DIR)) {
        trust.set(&found, true);
    }
    fs::write(dir.join(TRUST), trust.write()?)?;
    Ok((dir, into))
}

/// LE CRITÈRE de SV-541 : le paquet installé, le serveur résout ses
/// modèles dans son propre dossier, sous les données de Svarog.
#[test]
fn the_voice_package_reads_its_models_in_its_own_folder() -> TestResult {
    let (dir, into) = voice_data()?;
    let denoiser = ExtensionEffect {
        extension: EffectToken::new("voix-nette")?,
        effect: EffectToken::new("debruitage")?,
        enabled: true,
        values: std::collections::BTreeMap::new(),
    };
    let book = book(&dir);
    let def = book.find(&denoiser).ok_or("débruitage absent du livre")?;
    let Some(svarog_render::Shape::File { options, .. }) = def.params.first().map(|p| &p.shape)
    else {
        return Err("le modèle n'est pas un fichier du paquet".into());
    };
    let home = fs::canonicalize(&into)?;
    for file in options {
        let resolved = file.resolved().ok_or("modèle non résolu")?;
        assert!(
            std::path::Path::new(resolved).starts_with(&home),
            "{resolved}"
        );
    }
    assert_eq!(options.len(), 3);
    fs::remove_dir_all(&dir)?;
    Ok(())
}

#[test]
fn an_active_package_of_transitions_puts_them_in_the_book() -> TestResult {
    let dir = std::env::temp_dir().join(format!("svarog-effets-passages-{}", std::process::id()));
    // Absent au premier passage : rien à retirer n'est pas un échec.
    let _ = fs::remove_dir_all(&dir);
    let folder = dir.join(DIR).join("transitions-plus");
    fs::create_dir_all(&folder)?;
    fs::write(folder.join("extension.toml"), PLUS)?;
    let placed = svarog_timeline::ExtensionTransition {
        extension: EffectToken::new("transitions-plus")?,
        transition: EffectToken::new("diagonale-haut-gauche")?,
    };
    assert!(book(&dir).transition(&placed).is_none(), "jamais activé");
    let mut trust = Trust::default();
    for found in scan(&dir.join(DIR)) {
        trust.set(&found, true);
    }
    fs::write(dir.join(TRUST), trust.write()?)?;
    let found = book(&dir).transition(&placed).map(|def| def.xfade);
    fs::remove_dir_all(&dir)?;
    assert_eq!(found, Some("diagbr"));
    Ok(())
}
