//! Le gestionnaire en ligne de commande (SV-511) : la ligne lue, la
//! confiance oubliée d'une extension remplacée ou retirée, la
//! confirmation de `remove`.

use std::error::Error as StdError;
use std::ffi::OsString;
use std::fs;
use std::path::{Path, PathBuf};
use std::sync::Arc;

use svarog_review::{
    Git, Installer, MANIFEST, Packages, ServedPackages, Trust, pack_packages, scan,
};

use super::{Error, Manage, Shelf};

type TestResult = Result<(), Box<dyn StdError>>;

fn parsed(list: &[&str]) -> Result<Manage, Error> {
    let args: Vec<OsString> = list.iter().map(OsString::from).collect();
    Manage::parse(&args)
}

/// Un dossier vide, propre à l'épreuve `name`.
fn empty(name: &str) -> Result<PathBuf, Box<dyn StdError>> {
    let dir = std::env::temp_dir().join(format!("svarog-gerer-{name}-{}", std::process::id()));
    // Absent au premier passage : rien à retirer n'est pas un échec.
    let _ = fs::remove_dir_all(&dir);
    fs::create_dir_all(&dir)?;
    Ok(dir)
}

fn shelf(dir: &Path) -> Shelf {
    let root = dir.join("extensions");
    Shelf {
        installer: Installer::new(root.clone(), Arc::new(Git::system())),
        root,
        trust: dir.join("extensions.json"),
    }
}

fn source(dir: &Path, version: &str) -> Result<PathBuf, Box<dyn StdError>> {
    let source = dir.join("source");
    fs::create_dir_all(&source)?;
    let text = format!(
        "name = \"essai\"\ntitle = \"Essai\"\nversion = \"{version}\"\ncommand = [\"python3\", \"main.py\"]\n"
    );
    fs::write(source.join(MANIFEST), text)?;
    Ok(source)
}

/// Mène `manage` sur `shelf`, `answer` tapé à la confirmation ; ce qu'il
/// a écrit.
fn ran(manage: &Manage, shelf: &Shelf, answer: &str) -> Result<String, Error> {
    let mut out = Vec::new();
    manage.run(shelf, &mut out, &mut answer.as_bytes())?;
    Ok(String::from_utf8_lossy(&out).into_owned())
}

/// Le fichier de la confiance, l'extension `essai` activée.
fn trusted(shelf: &Shelf) -> TestResult {
    let mut trust = Trust::default();
    for found in scan(&shelf.root) {
        trust.set(&found, true);
    }
    fs::write(&shelf.trust, trust.write()?)?;
    Ok(())
}

fn active(shelf: &Shelf) -> Result<bool, Box<dyn StdError>> {
    let trust = Trust::read(&fs::read(&shelf.trust)?);
    Ok(scan(&shelf.root).iter().any(|found| trust.active(found)))
}

#[test]
fn each_subcommand_reads_its_arguments_and_flags() -> Result<(), Error> {
    assert_eq!(
        parsed(&["install", "/la", "--replace"])?,
        Manage::Install {
            source: "/la".into(),
            replace: true
        }
    );
    assert_eq!(parsed(&["list"])?, Manage::List);
    assert_eq!(parsed(&["catalogue"])?, Manage::Catalogue);
    assert_eq!(
        parsed(&["update", "essai"])?,
        Manage::Update("essai".into())
    );
    assert_eq!(
        parsed(&["remove", "essai", "--yes"])?,
        Manage::Remove {
            name: "essai".into(),
            yes: true
        }
    );
    Ok(())
}

#[test]
fn a_missing_argument_or_an_unknown_word_is_a_usage_error() {
    let lines: [&[&str]; 7] = [
        &[],
        &["install"],
        &["update", "a", "b"],
        &["list", "x"],
        &["catalogue", "x"],
        &["remove", "essai", "--force"],
        &["enlever", "essai"],
    ];
    for line in lines {
        let refused = parsed(line);
        assert!(
            matches!(&refused, Err(error @ Error::Usage(_)) if error.usage()),
            "{line:?}: {refused:?}"
        );
    }
}

/// LE CRITÈRE : `install` arrive désactivée, et remplacer oublie
/// l'activation de l'ancienne ; sans `--replace`, rien n'est remplacé.
#[test]
fn install_forgets_the_trust_of_a_replaced_extension() -> TestResult {
    let dir = empty("remplacer")?;
    let shelf = shelf(&dir);
    let from = source(&dir, "1.0")?.display().to_string();
    let said = ran(&parsed(&["install", &from])?, &shelf, "")?;
    assert!(
        said.contains("« Essai » 1.0 installée") && said.contains("désactivée"),
        "{said}"
    );
    trusted(&shelf)?;
    source(&dir, "2.0")?;
    let taken = ran(&parsed(&["install", &from])?, &shelf, "");
    assert!(
        matches!(&taken, Err(error @ Error::Taken { .. }) if !error.usage()),
        "{taken:?}"
    );
    assert!(active(&shelf)?, "un refus a oublié la confiance");
    ran(&parsed(&["install", &from, "--replace"])?, &shelf, "")?;
    let still = active(&shelf)?;
    fs::remove_dir_all(&dir)?;
    assert!(!still, "le remplaçant est actif");
    Ok(())
}

/// LE CRITÈRE : `remove` demande ; un refus ne retire rien, un oui
/// efface le dossier et oublie la confiance.
#[test]
fn remove_asks_and_forgets_the_trust() -> TestResult {
    let dir = empty("retirer")?;
    let shelf = shelf(&dir);
    let from = source(&dir, "1.0")?.display().to_string();
    ran(&parsed(&["install", &from])?, &shelf, "")?;
    trusted(&shelf)?;
    let declined = ran(&parsed(&["remove", "essai"])?, &shelf, "n\n");
    assert!(matches!(declined, Err(Error::Declined)), "{declined:?}");
    assert!(shelf.root.join("essai").is_dir());
    let said = ran(&parsed(&["remove", "essai"])?, &shelf, "oui\n")?;
    let trust = fs::read_to_string(&shelf.trust)?;
    let gone = !shelf.root.join("essai").exists();
    fs::remove_dir_all(&dir)?;
    assert!(said.contains("désinstallée"), "{said}");
    assert!(gone, "dossier resté");
    assert!(!trust.contains("essai"), "{trust}");
    Ok(())
}

/// La mutation qu'elle tue : un fichier de confiance créé par la ligne de
/// commande, aux droits par défaut, là où la fenêtre le veut privé.
#[test]
fn no_trust_file_is_created_by_the_command_line() -> TestResult {
    let dir = empty("sans-confiance")?;
    let shelf = shelf(&dir);
    let from = source(&dir, "1.0")?.display().to_string();
    ran(&parsed(&["install", &from])?, &shelf, "")?;
    ran(&parsed(&["remove", "essai", "--yes"])?, &shelf, "")?;
    let created = shelf.trust.exists();
    fs::remove_dir_all(&dir)?;
    assert!(!created);
    Ok(())
}

/// Les exemples emballés dans `dir` et servis en local ; le dossier
/// d'extensions de `dir`, qui lit ce catalogue.
fn catalogued(dir: &Path) -> Result<(ServedPackages, Shelf), Box<dyn StdError>> {
    let repository = Path::new(env!("CARGO_MANIFEST_DIR")).join("../..");
    let packed = pack_packages(
        &repository.join("examples/extensions"),
        &repository.join("packages/sources.toml"),
        &dir.join("paquets"),
    )?;
    let served = ServedPackages::new()?;
    let index = served.publish(&packed)?;
    let mut shelf = shelf(dir);
    shelf.installer = shelf.installer.with_packages(Packages::new(index));
    Ok((served, shelf))
}

/// LE CRITÈRE : `catalogue` liste les paquets, et `install <nom>` en
/// télécharge un, vérifié, qui arrive désactivé ; la liste le dit alors
/// installé. Le catalogue est servi en local.
#[test]
fn catalogue_lists_and_install_takes_a_package_by_name() -> TestResult {
    let dir = empty("catalogue")?;
    let (served, shelf) = catalogued(&dir)?;
    let listed = ran(&parsed(&["catalogue"])?, &shelf, "")?;
    let said = ran(&parsed(&["install", "marqueur"])?, &shelf, "")?;
    let again = ran(&parsed(&["catalogue"])?, &shelf, "")?;
    let hits = served.hits();
    fs::remove_dir_all(&dir)?;
    assert!(
        listed.contains("marqueur") && listed.contains("Montage"),
        "{listed}"
    );
    assert_eq!(listed.lines().count(), 15, "{listed}");
    assert!(
        said.contains("« Marqueur » 0.1.0 installée") && said.contains("désactivée"),
        "{said}"
    );
    assert!(
        again
            .lines()
            .any(|line| line.starts_with("marqueur") && line.contains("installé")),
        "{again}"
    );
    assert!(
        hits.contains(&"/marqueur-0.1.0.tar.gz".to_owned()),
        "{hits:?}"
    );
    Ok(())
}

/// La mutation qu'elle tue : un nom absent du catalogue rendu en code 1,
/// alors que c'est la ligne qui se corrige.
#[test]
fn an_unknown_package_is_a_usage_error() -> TestResult {
    let dir = empty("paquet-inconnu")?;
    let (_served, shelf) = catalogued(&dir)?;
    let refused = ran(&parsed(&["install", "inexistant"])?, &shelf, "");
    fs::remove_dir_all(&dir)?;
    assert!(
        matches!(&refused, Err(error) if error.usage() && error.to_string().contains("aucun paquet")),
        "{refused:?}"
    );
    Ok(())
}
