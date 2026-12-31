//! L'installation depuis un dossier et un exemple livré, la collision de
//! noms, la mise à jour depuis la source enregistrée, et le retrait
//! (SV-511).

use std::error::Error as StdError;
use std::fs;
use std::sync::Arc;

use super::scratch::{Dir, listed, write};
use crate::extension::install::ORIGIN;
use crate::extension::{
    EXAMPLES, Git, InstallError, Installer, MANIFEST, ManifestError, Origin, Source, scan,
};

type TestResult = Result<(), Box<dyn StdError>>;

fn installer(root: &Dir) -> Installer {
    Installer::new(root.join("extensions"), Arc::new(Git::system()))
}

/// LE CRITÈRE : un dossier s'installe sous le nom de son manifeste, sans
/// son `.git`, avec sa provenance à côté du manifeste, et Réglages le
/// lit valide.
#[test]
fn a_folder_is_copied_under_its_manifest_name_with_its_origin() -> TestResult {
    let site = Dir::new("dossier")?;
    let source = site.join("ailleurs/mon-dossier");
    write(&source, "essai", "1.0")?;
    fs::create_dir_all(source.join(".git"))?;
    fs::write(source.join(".git/HEAD"), "ref")?;
    let parsed = Source::parse(&source.display().to_string())?;
    let installed = installer(&site).install(&parsed, false)?;
    assert_eq!(installed.manifest.version, "1.0");
    assert!(!installed.replaced);
    assert!(installed.dir.join("main.py").is_file());
    assert!(!installed.dir.join(".git").exists());
    let origin = Origin::read(&installed.dir).ok_or("provenance absente")?;
    assert!(matches!(origin, Origin::Folder(_)), "{origin:?}");
    let found = scan(&site.join("extensions"));
    assert_eq!(found.len(), 1);
    assert!(found[0].manifest.is_ok());
    assert_eq!(listed(&site.join("extensions"))?, ["essai"]);
    Ok(())
}

/// La mutation qu'elle tue : une copie faite avant le jugement, qui
/// laisserait un dossier refusé dans le dossier des extensions.
#[test]
fn a_refused_manifest_leaves_nothing_behind() -> TestResult {
    let site = Dir::new("refuse")?;
    let source = site.join("source");
    write(&source, "Pas Un Nom", "1")?;
    let refused = installer(&site).install(&Source::Folder(source), false);
    assert!(
        matches!(refused, Err(InstallError::Manifest(ManifestError::Name(_)))),
        "{refused:?}"
    );
    assert!(listed(&site.join("extensions"))?.is_empty());
    Ok(())
}

/// LE CRITÈRE : une extension du même nom n'est jamais remplacée sans
/// qu'on l'ait demandé ; demandé, la nouvelle prend sa place.
#[test]
fn an_installed_name_is_replaced_only_when_asked() -> TestResult {
    let site = Dir::new("collision")?;
    let (first, second) = (site.join("v1"), site.join("v2"));
    write(&first, "essai", "1.0")?;
    write(&second, "essai", "2.0")?;
    let installer = installer(&site);
    installer.install(&Source::Folder(first), false)?;
    let refused = installer.install(&Source::Folder(second.clone()), false);
    match refused {
        Err(InstallError::Exists { name, version }) => {
            assert_eq!((name.as_str(), version.as_str()), ("essai", "1.0"));
        }
        other => return Err(format!("attendu un refus, eu {other:?}").into()),
    }
    let kept = fs::read_to_string(site.join("extensions/essai").join(MANIFEST))?;
    assert!(kept.contains("\"1.0\""));
    let replaced = installer.install(&Source::Folder(second), true)?;
    assert!(replaced.replaced);
    assert_eq!(replaced.manifest.version, "2.0");
    assert_eq!(listed(&site.join("extensions"))?, ["essai"]);
    Ok(())
}

/// LE CRITÈRE : une extension copiée d'un dossier se met à jour en
/// relisant ce dossier.
#[test]
fn an_update_reinstalls_from_the_recorded_folder() -> TestResult {
    let site = Dir::new("mise-a-jour")?;
    let source = site.join("source");
    write(&source, "essai", "1.0")?;
    let installer = installer(&site);
    installer.install(&Source::Folder(source.clone()), false)?;
    write(&source, "essai", "1.1")?;
    let updated = installer.update("essai")?;
    assert_eq!(updated.manifest.version, "1.1");
    assert!(Origin::read(&updated.dir).is_some());
    Ok(())
}

/// La mutation qu'elle tue : une extension posée à la main mise à jour
/// depuis on ne sait où.
#[test]
fn an_extension_without_origin_is_not_updated() -> TestResult {
    let site = Dir::new("sans-origine")?;
    write(&site.join("extensions/essai"), "essai", "1.0")?;
    let refused = installer(&site).update("essai");
    assert!(
        matches!(refused, Err(InstallError::NoOrigin(_))),
        "{refused:?}"
    );
    Ok(())
}

/// LE CRITÈRE : retirer efface le dossier de l'extension, et un nom
/// tapé ne remonte jamais hors du dossier des extensions.
#[test]
fn remove_erases_the_folder_and_refuses_a_path() -> TestResult {
    let site = Dir::new("retrait")?;
    write(&site.join("extensions/essai"), "essai", "1.0")?;
    fs::create_dir_all(site.join("voisin"))?;
    let installer = installer(&site);
    for name in ["../voisin", "voisin", "", "Essai"] {
        let refused = installer.remove(name);
        assert!(
            matches!(refused, Err(InstallError::Unknown(_))),
            "{name}: {refused:?}"
        );
    }
    installer.remove("essai")?;
    assert!(listed(&site.join("extensions"))?.is_empty());
    assert!(site.join("voisin").is_dir());
    Ok(())
}

/// LE CRITÈRE : chaque exemple livré s'installe depuis le binaire, et
/// Réglages le lit valide.
#[test]
fn every_shipped_example_installs_from_the_binary() -> TestResult {
    let site = Dir::new("exemples")?;
    let shelf = installer(&site);
    for example in &EXAMPLES {
        let installed = shelf.install(&Source::Example(example.name.into()), false)?;
        assert_eq!(installed.manifest.name, example.name);
        assert!(installed.dir.join(ORIGIN).is_file());
    }
    let found = scan(&site.join("extensions"));
    assert_eq!(found.len(), EXAMPLES.len());
    assert!(found.iter().all(|found| found.manifest.is_ok()));
    Ok(())
}

/// La mutation qu'elle tue : un exemple ajouté au dépôt, ou un fichier
/// ajouté à un exemple, que le binaire n'embarquerait pas.
#[test]
fn the_embedded_examples_are_the_examples_folder() -> TestResult {
    let folder = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../examples/extensions");
    let mut on_disk = Vec::new();
    for entry in fs::read_dir(&folder)? {
        let entry = entry?;
        for file in fs::read_dir(entry.path())? {
            let name = file?.file_name().to_string_lossy().into_owned();
            on_disk.push(format!("{}/{name}", entry.file_name().to_string_lossy()));
        }
    }
    let mut embedded: Vec<String> = EXAMPLES
        .iter()
        .flat_map(|example| {
            example
                .files
                .iter()
                .map(|(path, _)| format!("{}/{path}", example.name))
        })
        .collect();
    on_disk.sort();
    embedded.sort();
    assert_eq!(embedded, on_disk);
    Ok(())
}
