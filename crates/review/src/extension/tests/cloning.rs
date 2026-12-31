//! Git (SV-511) : la règle des adresses, le clone par la vraie commande
//! sur un dépôt local, sans réseau, et la mise à jour par
//! `git pull --ff-only`.

use std::error::Error as StdError;
use std::path::{Path, PathBuf};
use std::process::Command;
use std::sync::Arc;

use super::scratch::{Dir, manifest};
use crate::extension::{Fetch, Git, InstallError, Installer, MANIFEST, Origin, Source};

type TestResult = Result<(), Box<dyn StdError>>;

/// `git` dans `dir`, sans configuration de l'utilisateur.
fn git(dir: &Path, args: &[&str]) -> TestResult {
    let status = Command::new("git")
        .args([
            "-c",
            "user.name=Essai",
            "-c",
            "user.email=essai@exemple.org",
        ])
        .args([
            "-c",
            "commit.gpgsign=false",
            "-c",
            "init.defaultBranch=main",
        ])
        .args(args)
        .current_dir(dir)
        .env("GIT_CONFIG_GLOBAL", "/dev/null")
        .env("GIT_CONFIG_NOSYSTEM", "1")
        .status()?;
    if !status.success() {
        return Err(format!("git {args:?} a échoué").into());
    }
    Ok(())
}

/// Un dépôt local dont la tête porte l'extension `name` en `version`.
fn repository(site: &Dir, name: &str) -> Result<PathBuf, Box<dyn StdError>> {
    let repo = site.join("depot");
    std::fs::create_dir_all(&repo)?;
    git(&repo, &["init", "-q"])?;
    commit(&repo, name, "1.0")?;
    Ok(repo)
}

fn commit(repo: &Path, name: &str, version: &str) -> TestResult {
    std::fs::write(repo.join(MANIFEST), manifest(name, version))?;
    git(repo, &["add", MANIFEST])?;
    git(repo, &["commit", "-q", "-m", version])
}

/// Le vrai git, l'adresse admise remplacée par celle du dépôt local :
/// l'épreuve passe par la règle, puis clone sans réseau.
struct Local {
    repo: PathBuf,
}

impl Fetch for Local {
    fn clone_repository(&self, _address: &str, dest: &Path) -> Result<(), InstallError> {
        let local = format!("file://{}", self.repo.display());
        Git::system().clone_repository(&local, dest)
    }

    fn pull(&self, dir: &Path) -> Result<(), InstallError> {
        Git::system().pull(dir)
    }
}

/// LE CRITÈRE : seules `https://` et `git@` passent ; `file://`, `ext::`
/// et une adresse qui se lirait en option sont refusées.
#[test]
fn only_https_and_ssh_addresses_pass_the_rule() {
    for admitted in ["https://exemple.org/a/b.git", "git@exemple.org:a/b.git"] {
        assert_eq!(
            Source::parse(admitted).ok(),
            Some(Source::Git(admitted.into()))
        );
    }
    let refused = [
        "file:///tmp/depot",
        "ext::sh -c touch% /tmp/pwned",
        "http://exemple.org/a.git",
        "ssh://exemple.org/a.git",
        "git@-oProxyCommand=touch:a",
        "https://",
        "https://exemple.org/a b",
    ];
    for address in refused {
        let parsed = Source::parse(address);
        assert!(
            matches!(parsed, Err(InstallError::Address(_))),
            "{address}: {parsed:?}"
        );
    }
}

/// LE CRITÈRE : la commande de clone, son adresse donnée, clone un dépôt
/// local en profondeur 1.
#[test]
fn the_clone_command_clones_a_local_repository() -> TestResult {
    let site = Dir::new("clone")?;
    let repo = repository(&site, "essai")?;
    let dest = site.join("copie");
    Git::system().clone_repository(&format!("file://{}", repo.display()), &dest)?;
    assert!(dest.join(MANIFEST).is_file());
    let shallow = std::fs::read_to_string(dest.join(".git/shallow")).is_ok();
    assert!(shallow, "le clone n'est pas en profondeur 1");
    Ok(())
}

/// LE CRITÈRE : une extension clonée garde son dépôt et sa provenance,
/// et se met à jour par une avance directe.
#[test]
fn a_cloned_extension_updates_by_fast_forward() -> TestResult {
    let site = Dir::new("depot-maj")?;
    let repo = repository(&site, "essai")?;
    let shelf = Installer::new(
        site.join("extensions"),
        Arc::new(Local { repo: repo.clone() }),
    );
    let address = Source::parse("https://exemple.org/essai.git")?;
    let installed = shelf.install(&address, false)?;
    assert_eq!(installed.manifest.version, "1.0");
    let origin = Origin::read(&installed.dir);
    assert_eq!(
        origin,
        Some(Origin::Git("https://exemple.org/essai.git".into()))
    );
    commit(&repo, "essai", "1.1")?;
    let updated = shelf.update("essai")?;
    assert_eq!(updated.manifest.version, "1.1");
    Ok(())
}

/// La mutation qu'elle tue : git qui échoue, et une installation qui
/// rendrait quand même un dossier vide.
#[test]
fn a_failed_clone_installs_nothing() -> TestResult {
    let site = Dir::new("depot-absent")?;
    let local = Local {
        repo: site.join("nulle-part"),
    };
    let installer = Installer::new(site.join("extensions"), Arc::new(local));
    let refused = installer.install(&Source::parse("git@exemple.org:a/b.git")?, false);
    assert!(matches!(refused, Err(InstallError::Git(_))), "{refused:?}");
    assert!(super::scratch::listed(&site.join("extensions"))?.is_empty());
    Ok(())
}
