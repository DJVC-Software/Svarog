//! Le catalogue des paquets (SV-529) : ce que `just paquets` fabrique,
//! servi par un serveur local, installé par le gestionnaire de SV-511.
//! Aucune épreuve ne touche le réseau.

use std::error::Error as StdError;
use std::fs;
use std::path::{Path, PathBuf};
use std::sync::Arc;

use super::scratch::{Dir, listed};
use crate::extension::catalog::digest;
use crate::extension::{
    Git, Index, InstallError, Installer, Origin, PackageError, Packages, Packed, Served, pack, scan,
};

type TestResult = Result<(), Box<dyn StdError>>;

fn repository(path: &str) -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("../..")
        .join(path)
}

/// Les exemples emballés dans `site`, comme `just paquets` le fait.
pub(crate) fn packed(site: &Dir) -> Result<Packed, Box<dyn StdError>> {
    Ok(pack(
        &repository("examples/extensions"),
        &repository("packages/sources.toml"),
        &site.join("paquets"),
    )?)
}

/// Les exemples emballés et servis ; le serveur, et de quoi installer
/// dans `site/extensions` depuis son index.
pub(crate) fn published(site: &Dir) -> Result<(Served, Installer), Box<dyn StdError>> {
    let served = Served::new()?;
    let index = served.publish(&packed(site)?)?;
    let installer = Installer::new(site.join("extensions"), Arc::new(Git::system()))
        .with_packages(Packages::new(index));
    Ok((served, installer))
}

/// LE CRITÈRE de `just paquets` : chaque archive a la taille et
/// l'empreinte que l'index annonce, calculées ici sur ses octets, et
/// l'index du dépôt est celui que les exemples donnent aujourd'hui.
#[test]
fn the_packed_archives_match_the_committed_index() -> TestResult {
    let site = Dir::new("emballer")?;
    let packed = packed(&site)?;
    assert_eq!(packed.index.packages.len(), 11);
    for (package, archive) in packed.index.packages.iter().zip(&packed.archives) {
        let bytes = fs::read(archive)?;
        assert_eq!(package.size, bytes.len() as u64, "{}", package.name);
        assert_eq!(package.sha256, digest(&bytes), "{}", package.name);
    }
    let committed = Index::parse(&fs::read(repository("packages/index.json"))?)?;
    assert_eq!(
        committed, packed.index,
        "packages/index.json n'est plus celui des exemples : relance `just paquets`"
    );
    Ok(())
}

/// La mutation qu'elle tue : une archive qui garderait une date ou un
/// ordre de fichiers, et dont l'empreinte changerait d'une fois à l'autre.
#[test]
fn packing_twice_gives_the_same_bytes() -> TestResult {
    let (first, second) = (Dir::new("deux-a")?, Dir::new("deux-b")?);
    let (a, b) = (packed(&first)?, packed(&second)?);
    assert_eq!(a.index, b.index);
    Ok(())
}

/// LE CRITÈRE : chaque paquet du catalogue se télécharge, se vérifie et
/// s'installe désactivé, sa provenance gardée ; Réglages le lit valide.
#[test]
fn every_package_installs_from_the_local_catalogue() -> TestResult {
    let site = Dir::new("catalogue")?;
    let (served, installer) = published(&site)?;
    let catalogue = installer.packages().read()?;
    for package in &catalogue.packages {
        let entered = installer.install(&installer.resolve(&package.name)?, false)?;
        assert_eq!(entered.manifest.version, package.version);
        let origin = Origin::read(&entered.dir).ok_or("provenance absente")?;
        assert!(
            matches!(&origin, Origin::Package { name, .. } if *name == package.name),
            "{origin:?}"
        );
    }
    let found = scan(&site.join("extensions"));
    assert_eq!(found.len(), 11);
    assert!(found.iter().all(|found| found.manifest.is_ok()));
    assert!(
        served
            .hits()
            .iter()
            .any(|hit| hit == "/marqueur-0.1.0.tar.gz")
    );
    Ok(())
}

/// `index` servi à la place de celui du catalogue.
fn altered(served: &Served, index: &Index) -> Result<(), Box<dyn StdError>> {
    served.put("/index.json", serde_json::to_vec(index)?);
    Ok(())
}

/// LE CRITÈRE : une archive dont l'empreinte diffère est refusée, et rien
/// ne reste dans le dossier des extensions.
#[test]
fn a_wrong_fingerprint_is_refused_and_leaves_nothing() -> TestResult {
    let site = Dir::new("empreinte")?;
    let (served, installer) = published(&site)?;
    let mut index = installer.packages().read()?;
    for package in &mut index.packages {
        package.sha256 = "0".repeat(64);
    }
    altered(&served, &index)?;
    let refused = installer
        .resolve("marqueur")
        .and_then(|source| installer.install(&source, false));
    assert!(
        matches!(
            refused,
            Err(InstallError::Package(PackageError::Fingerprint(ref name))) if name == "marqueur"
        ),
        "{refused:?}"
    );
    assert!(listed(&site.join("extensions"))?.is_empty());
    Ok(())
}

/// LE CRITÈRE : un paquet qui demande un Svarog plus récent est refusé
/// avant que son archive soit demandée.
#[test]
fn a_package_for_a_newer_svarog_is_refused_before_downloading() -> TestResult {
    let site = Dir::new("trop-ancien")?;
    let (served, installer) = published(&site)?;
    let mut index = installer.packages().read()?;
    for package in &mut index.packages {
        package.svarog = "999.0.0".into();
    }
    altered(&served, &index)?;
    let refused = installer
        .resolve("plans")
        .and_then(|source| installer.install(&source, false));
    assert!(
        matches!(
            refused,
            Err(InstallError::Package(PackageError::TooOld { .. }))
        ),
        "{refused:?}"
    );
    assert!(refused.is_err_and(|error| error.to_string().contains("999.0.0")));
    assert!(!served.hits().iter().any(|hit| hit.ends_with(".tar.gz")));
    assert!(listed(&site.join("extensions"))?.is_empty());
    Ok(())
}

/// LE CRITÈRE : sans réseau, le message le dit et propose l'installation
/// hors ligne ; rien ne reste.
#[test]
fn an_absent_network_is_said_plainly() -> TestResult {
    let site = Dir::new("hors-ligne")?;
    // Un port pris puis rendu : plus personne n'y écoute.
    let port = std::net::TcpListener::bind("127.0.0.1:0")?
        .local_addr()?
        .port();
    let installer = Installer::new(site.join("extensions"), Arc::new(Git::system()))
        .with_packages(Packages::new(format!("http://127.0.0.1:{port}/index.json")));
    let refused = installer.resolve("marqueur");
    assert!(
        matches!(
            refused,
            Err(InstallError::Package(PackageError::Unreachable(_)))
        ),
        "{refused:?}"
    );
    let said = refused
        .err()
        .map(|error| error.to_string())
        .unwrap_or_default();
    assert!(said.contains("depuis un dossier ou une archive"), "{said}");
    assert!(!site.join("extensions").exists() || listed(&site.join("extensions"))?.is_empty());
    Ok(())
}

/// La mutation qu'elle tue : un catalogue lu en clair sur un autre hôte
/// que le poste.
#[test]
fn a_catalogue_outside_https_is_refused() {
    let read = Packages::new("http://exemple.org/index.json").read();
    assert!(matches!(read, Err(PackageError::Address(_))), "{read:?}");
}

/// LE CRITÈRE : Mettre à jour un paquet relit son catalogue et installe
/// la version qu'il annonce.
#[test]
fn updating_a_package_rereads_its_catalogue() -> TestResult {
    let site = Dir::new("paquet-a-jour")?;
    let (served, installer) = published(&site)?;
    installer.install(&installer.resolve("marqueur")?, false)?;
    let mut index = installer.packages().read()?;
    for package in index.packages.iter_mut().filter(|p| p.name == "marqueur") {
        package.version = "0.2.0".into();
    }
    altered(&served, &index)?;
    let updated = installer.update("marqueur")?;
    assert!(updated.replaced);
    let origin = Origin::read(&updated.dir).ok_or("provenance absente")?;
    assert!(
        matches!(&origin, Origin::Package { version, .. } if version == "0.2.0"),
        "{origin:?}"
    );
    Ok(())
}

/// Un exemple installé avant SV-529 se met à jour depuis le paquet du
/// même nom.
#[test]
fn an_example_installed_before_the_catalogue_updates_from_it() -> TestResult {
    let site = Dir::new("ancien-exemple")?;
    let (_served, installer) = published(&site)?;
    let dir = site.join("extensions/retro");
    fs::create_dir_all(&dir)?;
    fs::copy(
        repository("examples/extensions/retro/extension.toml"),
        dir.join("extension.toml"),
    )?;
    fs::write(
        dir.join(".svarog-origin.json"),
        r#"{"kind":"example","source":"retro"}"#,
    )?;
    let updated = installer.update("retro")?;
    assert!(updated.dir.join("README.md").is_file());
    let origin = Origin::read(&updated.dir).ok_or("provenance absente")?;
    assert!(matches!(origin, Origin::Package { .. }), "{origin:?}");
    Ok(())
}
