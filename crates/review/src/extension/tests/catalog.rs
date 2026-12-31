//! Les dossiers trouvés, et la confiance qu'on leur donne.

use std::error::Error as StdError;
use std::fs;
use std::path::PathBuf;

use crate::extension::{Found, MANIFEST, ManifestError, Trust, scan};

type TestResult = Result<(), Box<dyn StdError>>;

/// Le manifeste de référence ; son empreinte est celle que `sha256sum`
/// (coreutils) en donne, pas celle que le code calcule.
const WRITTEN: &str = "name = \"miniatures\"\ntitle = \"Miniatures\"\nversion = \"0.1.0\"\n\
                       command = [\"python3\", \"main.py\"]\n";
const DIGEST: &str = "ed6749829f049559acfca0d5853141751b619708487dae90dca90e8f64e58f29";

/// Un dossier d'extensions neuf, nommé `name`.
fn root(name: &str) -> Result<PathBuf, Box<dyn StdError>> {
    let root =
        std::env::temp_dir().join(format!("svarog-extensions-{name}-{}", std::process::id()));
    // Absent au premier passage : rien à retirer n'est pas un échec.
    let _ = fs::remove_dir_all(&root);
    fs::create_dir_all(&root)?;
    Ok(root)
}

/// L'extension `folder` sous `root`, au manifeste `text`.
fn place(root: &std::path::Path, folder: &str, text: &str) -> std::io::Result<()> {
    fs::create_dir_all(root.join(folder))?;
    fs::write(root.join(folder).join(MANIFEST), text)
}

#[test]
fn each_folder_is_found_by_name_with_the_digest_of_its_manifest() -> TestResult {
    let root = root("trouvees")?;
    place(&root, "miniatures", WRITTEN)?;
    fs::create_dir_all(root.join("aaa-vide"))?;
    fs::write(root.join("pas-un-dossier.toml"), WRITTEN)?;
    let found = scan(&root);
    fs::remove_dir_all(&root)?;
    let folders: Vec<&str> = found.iter().map(|found| found.folder.as_str()).collect();
    assert_eq!(folders, ["aaa-vide", "miniatures"]);
    assert_eq!(found[1].digest, DIGEST);
    assert!(found[1].manifest.is_ok(), "{:?}", found[1].manifest);
    Ok(())
}

/// LE CRITÈRE : un manifeste invalide est montré avec sa raison.
///
/// La mutation qu'il tue : le dossier sans manifeste tu, et l'auteur qui
/// ne sait pas pourquoi son extension manque.
#[test]
fn a_folder_without_a_manifest_is_listed_with_its_reason() -> TestResult {
    let root = root("sans-manifeste")?;
    fs::create_dir_all(root.join("brouillon"))?;
    let found = scan(&root);
    fs::remove_dir_all(&root)?;
    let reason = found[0].manifest.as_ref().err().map(ToString::to_string);
    assert!(
        reason
            .as_deref()
            .is_some_and(|reason| reason.contains(MANIFEST)),
        "{reason:?}"
    );
    Ok(())
}

#[test]
fn a_missing_extensions_folder_holds_no_extension() {
    assert!(scan(std::path::Path::new("/nulle-part/extensions")).is_empty());
}

/// L'extension de référence, valide, sous l'empreinte `digest`.
fn found(digest: &str) -> Result<Found, ManifestError> {
    Ok(Found {
        folder: "miniatures".into(),
        dir: PathBuf::from("/ext/miniatures"),
        digest: digest.into(),
        manifest: Ok(crate::extension::Manifest::parse(WRITTEN, "miniatures")?),
    })
}

#[test]
fn an_activated_extension_is_active_and_survives_the_file() -> TestResult {
    let found = found(DIGEST)?;
    let mut trust = Trust::default();
    assert!(!trust.active(&found), "active sans activation");
    trust.set(&found, true);
    let reread = Trust::read(&trust.write()?);
    assert!(reread.active(&found));
    trust.set(&found, false);
    assert!(!trust.active(&found));
    Ok(())
}

/// LE CRITÈRE : un manifeste modifié redevient inactif.
///
/// La mutation qu'il tue : l'activation retenue au seul nom, et une
/// commande changée en douce lancée sans que Réglages l'ait montrée.
#[test]
fn a_modified_manifest_becomes_inactive() -> TestResult {
    let mut trust = Trust::default();
    trust.set(&found(DIGEST)?, true);
    let modified = found(&"0".repeat(64))?;
    assert!(!trust.active(&modified));
    Ok(())
}

#[test]
fn an_invalid_extension_cannot_be_activated() {
    let invalid = Found {
        folder: "brouillon".into(),
        dir: PathBuf::from("/ext/brouillon"),
        digest: DIGEST.into(),
        manifest: Err(ManifestError::Command),
    };
    let mut trust = Trust::default();
    trust.set(&invalid, true);
    assert!(!trust.active(&invalid));
    assert_eq!(trust, Trust::default());
}

#[test]
fn an_unreadable_trust_file_trusts_nothing() {
    assert_eq!(Trust::read(b"{pas du json"), Trust::default());
}
