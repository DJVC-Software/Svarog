//! Le squelette d'une extension (SV-498) : la ligne lue, le nom jugé, et
//! les fichiers écrits que la fenêtre reconnaît.

use std::error::Error as StdError;
use std::ffi::OsString;
use std::fs;
use std::path::PathBuf;

use svarog_review::scan;

use super::{Error, Language, New};

type TestResult = Result<(), Box<dyn StdError>>;

fn parsed(list: &[&str]) -> Result<New, Error> {
    let args: Vec<OsString> = list.iter().map(OsString::from).collect();
    New::parse(&args)
}

/// Un dossier vide, propre à l'épreuve `name`.
fn empty(name: &str) -> Result<PathBuf, Box<dyn StdError>> {
    let dir = std::env::temp_dir().join(format!("svarog-kit-{name}-{}", std::process::id()));
    // Absent au premier passage : rien à retirer n'est pas un échec.
    let _ = fs::remove_dir_all(&dir);
    fs::create_dir_all(&dir)?;
    Ok(dir)
}

#[test]
fn python_is_the_default_and_each_flag_picks_its_language() -> TestResult {
    assert_eq!(parsed(&["new", "essai"])?.language, Language::Python);
    assert_eq!(
        parsed(&["new", "essai", "--node"])?.language,
        Language::Node
    );
    let rust = parsed(&["new", "essai", "--rust", "--dir", "/la"])?;
    assert_eq!(rust.language, Language::Rust);
    assert_eq!(rust.dir, Some(PathBuf::from("/la")));
    Ok(())
}

#[test]
fn a_line_without_a_name_or_with_an_unknown_flag_is_refused() {
    assert!(matches!(parsed(&["new"]), Err(Error::Usage(_))));
    assert!(matches!(parsed(&["remove", "essai"]), Err(Error::Usage(_))));
    assert!(matches!(
        parsed(&["new", "essai", "--go"]),
        Err(Error::Usage(_))
    ));
}

/// LE CRITÈRE : chaque squelette porte un manifeste que la fenêtre
/// accepte, son outil, son épreuve et son README, sans marque restée.
///
/// Les mutations qu'il tue : un modèle oublié dans un langage ; une marque
/// `{{nom}}` laissée dans un fichier ; un manifeste que `scan` refuserait.
#[test]
fn every_skeleton_is_an_extension_the_window_accepts() -> TestResult {
    let dir = empty("langages")?;
    let expected = [
        ("en-python", "--python", ["main.py", "test_main.py"]),
        ("en-node", "--node", ["server.mjs", "server.test.mjs"]),
        ("en-rust", "--rust", ["Cargo.toml", "src/main.rs"]),
    ];
    for (name, flag, files) in expected {
        let root = parsed(&["new", name, flag])?.create(&dir)?;
        for file in files.iter().chain(&["README.md"]) {
            let text = fs::read_to_string(root.join(file))?;
            assert!(!text.contains("{{"), "{name}/{file} garde une marque");
        }
    }
    let found = scan(&dir);
    fs::remove_dir_all(&dir)?;
    let titles: Vec<String> = found
        .into_iter()
        .map(|found| found.manifest.map(|manifest| manifest.title))
        .collect::<Result<_, _>>()?;
    assert_eq!(titles, ["En node", "En python", "En rust"]);
    Ok(())
}

/// Les mutations qu'il tue : un nom que la fenêtre refuserait écrit quand
/// même ; un dossier existant écrasé, et le travail de l'auteur perdu.
#[test]
fn a_bad_name_or_an_existing_folder_writes_nothing() -> TestResult {
    let dir = empty("refus")?;
    let bad = parsed(&["new", "Mon Outil"])?.create(&dir);
    assert!(matches!(bad, Err(Error::Name(_))), "{bad:?}");
    fs::create_dir_all(dir.join("pris"))?;
    fs::write(dir.join("pris").join("main.py"), "à moi")?;
    let taken = parsed(&["new", "pris"])?.create(&dir);
    let kept = fs::read_to_string(dir.join("pris").join("main.py"))?;
    let listed = fs::read_dir(&dir)?.count();
    fs::remove_dir_all(&dir)?;
    assert!(matches!(taken, Err(Error::Exists(_))), "{taken:?}");
    assert_eq!(kept, "à moi");
    assert_eq!(listed, 1);
    Ok(())
}
