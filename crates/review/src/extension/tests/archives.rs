//! Les archives (SV-511) : une `.zip` et une `.tar.gz` s'installent ; une
//! archive malveillante ne sort jamais de son dossier, et ne dépasse
//! jamais la borne.

use std::error::Error as StdError;
use std::fs::{self, File};
use std::io::Write as _;
use std::path::Path;
use std::sync::Arc;

use flate2::Compression;
use flate2::write::GzEncoder;
use zip::write::SimpleFileOptions;

use super::scratch::{Dir, listed, manifest};
use crate::extension::{Git, InstallError, Installer, Limits, MANIFEST, Origin, Source};

type TestResult = Result<(), Box<dyn StdError>>;

/// Une entrée d'archive d'épreuve.
enum Entry<'a> {
    File(&'a str, &'a [u8]),
    Link(&'a str, &'a str),
}

fn zipped(path: &Path, entries: &[Entry<'_>]) -> TestResult {
    let mut writer = zip::ZipWriter::new(File::create(path)?);
    let options = SimpleFileOptions::default();
    for entry in entries {
        match entry {
            Entry::File(name, bytes) => {
                writer.start_file(*name, options)?;
                writer.write_all(bytes)?;
            }
            Entry::Link(name, target) => writer.add_symlink(*name, *target, options)?,
        }
    }
    writer.finish()?;
    Ok(())
}

/// Une `.tar.gz`, chaque nom écrit tel quel dans l'en-tête : `tar`
/// refuserait d'écrire un `..`, une archive hostile ne se gêne pas.
fn tarred(path: &Path, entries: &[Entry<'_>]) -> TestResult {
    let gz = GzEncoder::new(File::create(path)?, Compression::default());
    let mut builder = tar::Builder::new(gz);
    for entry in entries {
        let mut header = tar::Header::new_old();
        let (name, bytes, kind) = match entry {
            Entry::File(name, bytes) => (*name, *bytes, tar::EntryType::Regular),
            Entry::Link(name, target) => {
                header.set_link_name(target)?;
                (*name, &b""[..], tar::EntryType::Symlink)
            }
        };
        header.as_old_mut().name[..name.len()].copy_from_slice(name.as_bytes());
        header.set_entry_type(kind);
        header.set_size(bytes.len() as u64);
        header.set_mode(0o644);
        header.set_cksum();
        builder.append(&header, bytes)?;
    }
    builder.into_inner()?.finish()?;
    Ok(())
}

fn installer(site: &Dir) -> Installer {
    Installer::new(site.join("extensions"), Arc::new(Git::system()))
}

/// LE CRITÈRE : une `.zip` faite d'un dossier et une `.tar.gz` à plat
/// s'installent, chacune avec sa provenance.
#[test]
fn a_zip_and_a_tarball_install() -> TestResult {
    let site = Dir::new("archives")?;
    let (zip_text, tar_text) = (manifest("en-zip", "1"), manifest("en-tar", "1"));
    let zip_path = site.join("en-zip.zip");
    zipped(
        &zip_path,
        &[
            Entry::File("en-zip-0.1/extension.toml", zip_text.as_bytes()),
            Entry::File("en-zip-0.1/main.py", b"print(1)\n"),
        ],
    )?;
    let tar_path = site.join("en-tar.tar.gz");
    tarred(&tar_path, &[Entry::File(MANIFEST, tar_text.as_bytes())])?;
    let shelf = installer(&site);
    for path in [&zip_path, &tar_path] {
        let installed = shelf.install(&Source::parse(&path.display().to_string())?, false)?;
        assert!(matches!(
            Origin::read(&installed.dir),
            Some(Origin::Archive(_))
        ));
    }
    assert!(site.join("extensions/en-zip/main.py").is_file());
    assert_eq!(listed(&site.join("extensions"))?, ["en-tar", "en-zip"]);
    Ok(())
}

/// LE CRITÈRE : un chemin `..` ou absolu est refusé, dans les deux
/// formats, et rien n'est écrit hors du dossier ni dans les extensions.
#[test]
fn an_entry_that_climbs_out_is_refused() -> TestResult {
    let site = Dir::new("evasion")?;
    let text = manifest("evade", "1");
    let names = ["../evade.txt", "a/../../evade.txt", "/tmp/svarog-evade.txt"];
    for (index, name) in names.iter().enumerate() {
        let entries = [
            Entry::File(MANIFEST, text.as_bytes()),
            Entry::File(name, b"dehors"),
        ];
        let zip_path = site.join(format!("{index}.zip"));
        zipped(&zip_path, &entries)?;
        let tar_path = site.join(format!("{index}.tar.gz"));
        tarred(&tar_path, &entries)?;
        for path in [zip_path, tar_path] {
            let refused = installer(&site).install(&Source::Archive(path.clone()), false);
            assert!(
                matches!(refused, Err(InstallError::Escape(_))),
                "{}: {refused:?}",
                path.display()
            );
        }
    }
    assert!(!site.join("evade.txt").exists());
    assert!(listed(&site.join("extensions"))?.is_empty());
    Ok(())
}

/// LE CRITÈRE : un lien symbolique est refusé, dans les deux formats :
/// un lien vers le dehors, suivi d'un fichier écrit à travers lui, est le
/// tour classique d'une archive hostile.
#[test]
fn a_symbolic_link_is_refused() -> TestResult {
    let site = Dir::new("lien")?;
    let text = manifest("lien", "1");
    let entries = [
        Entry::File(MANIFEST, text.as_bytes()),
        Entry::Link("dehors", "/"),
        Entry::File("dehors/tmp/svarog-lien.txt", b"dehors"),
    ];
    let (zip_path, tar_path) = (site.join("lien.zip"), site.join("lien.tar.gz"));
    zipped(&zip_path, &entries)?;
    tarred(&tar_path, &entries)?;
    for path in [zip_path, tar_path] {
        let refused = installer(&site).install(&Source::Archive(path), false);
        assert!(matches!(refused, Err(InstallError::Link(_))), "{refused:?}");
    }
    assert!(!Path::new("/tmp/svarog-lien.txt").exists());
    assert!(listed(&site.join("extensions"))?.is_empty());
    Ok(())
}

/// LE CRITÈRE : la borne se compte sur les octets extraits, pas sur ce
/// que l'archive annonce ; et sur le nombre de fichiers.
#[test]
fn an_archive_larger_than_the_bound_is_refused() -> TestResult {
    let site = Dir::new("taille")?;
    let text = manifest("gros", "1");
    let zeros = vec![0_u8; 64 * 1024];
    let path = site.join("gros.zip");
    zipped(
        &path,
        &[
            Entry::File(MANIFEST, text.as_bytes()),
            Entry::File("zeros.bin", &zeros),
        ],
    )?;
    assert!(
        fs::metadata(&path)?.len() < 4 * 1024,
        "l'archive doit être petite"
    );
    let mut small = installer(&site);
    small.limits = Limits {
        bytes: 16 * 1024,
        entries: 100,
    };
    let refused = small.install(&Source::Archive(path.clone()), false);
    assert!(
        matches!(refused, Err(InstallError::TooLarge(_))),
        "{refused:?}"
    );
    small.limits = Limits {
        bytes: 1024 * 1024,
        entries: 1,
    };
    let refused = small.install(&Source::Archive(path), false);
    assert!(
        matches!(refused, Err(InstallError::TooLarge(_))),
        "{refused:?}"
    );
    assert!(listed(&site.join("extensions"))?.is_empty());
    Ok(())
}

/// La mutation qu'elle tue : une archive sans manifeste en tête installée
/// sous un nom deviné.
#[test]
fn an_archive_without_a_manifest_on_top_is_refused() -> TestResult {
    let site = Dir::new("sans-manifeste")?;
    let path = site.join("vide.zip");
    zipped(
        &path,
        &[
            Entry::File("a/main.py", b"1"),
            Entry::File("b/main.py", b"2"),
        ],
    )?;
    let refused = installer(&site).install(&Source::Archive(path), false);
    assert!(matches!(refused, Err(InstallError::Missing)), "{refused:?}");
    Ok(())
}
