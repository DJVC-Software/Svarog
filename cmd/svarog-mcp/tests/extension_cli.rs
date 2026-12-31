//! `svarog-mcp extension install|list|update|remove` (SV-511), le vrai
//! binaire, sur un dossier de données provisoire : jamais celui de
//! l'utilisateur. Chaque sous-commande, et son code de sortie : 0 fait,
//! 1 refusé, 2 pour une ligne à corriger.

use std::error::Error as StdError;
use std::fs;
use std::path::{Path, PathBuf};
use std::process::{Command, Output, Stdio};

type TestResult = Result<(), Box<dyn StdError>>;

/// Un dossier de données neuf, propre à l'épreuve `name`.
fn data(name: &str) -> Result<PathBuf, Box<dyn StdError>> {
    let dir = std::env::temp_dir().join(format!("svarog-cli-ext-{name}-{}", std::process::id()));
    // Absent au premier passage : rien à retirer n'est pas un échec.
    let _ = fs::remove_dir_all(&dir);
    fs::create_dir_all(&dir)?;
    Ok(dir)
}

/// `svarog-mcp extension <args>`, ses données sous `data`.
fn extension(data: &Path, args: &[&str]) -> Result<Output, Box<dyn StdError>> {
    Ok(Command::new(env!("CARGO_BIN_EXE_svarog-mcp"))
        .arg("extension")
        .args(args)
        .env("SVAROG_DATA_DIR", data)
        .stdin(Stdio::null())
        .output()?)
}

fn said(output: &Output) -> String {
    format!(
        "{}{}",
        String::from_utf8_lossy(&output.stdout),
        String::from_utf8_lossy(&output.stderr)
    )
}

fn source(data: &Path, version: &str) -> Result<String, Box<dyn StdError>> {
    let dir = data.join("source");
    fs::create_dir_all(&dir)?;
    let text = format!(
        "name = \"essai\"\ntitle = \"Essai\"\nversion = \"{version}\"\ncommand = [\"python3\", \"main.py\"]\n"
    );
    fs::write(dir.join("extension.toml"), text)?;
    Ok(dir.display().to_string())
}

/// LE CRITÈRE : chaque sous-commande fait ce qu'elle dit, dans le dossier
/// des extensions des données, et rend le code de la CLI.
#[test]
fn each_subcommand_runs_with_the_cli_exit_codes() -> TestResult {
    let data = data("bout-a-bout")?;
    let from = source(&data, "1.0")?;
    let installed = extension(&data, &["install", &from])?;
    assert_eq!(installed.status.code(), Some(0), "{}", said(&installed));
    assert!(data.join("extensions/essai/extension.toml").is_file());
    let again = extension(&data, &["install", &from])?;
    assert_eq!(again.status.code(), Some(1), "{}", said(&again));
    assert!(said(&again).contains("--replace"), "{}", said(&again));
    let listed = extension(&data, &["list"])?;
    assert_eq!(listed.status.code(), Some(0));
    assert!(said(&listed).contains("essai") && said(&listed).contains("inactive"));
    source(&data, "1.1")?;
    let updated = extension(&data, &["update", "essai"])?;
    assert_eq!(updated.status.code(), Some(0), "{}", said(&updated));
    assert!(said(&updated).contains("est en 1.1"), "{}", said(&updated));
    let declined = extension(&data, &["remove", "essai"])?;
    assert_eq!(declined.status.code(), Some(1), "{}", said(&declined));
    let removed = extension(&data, &["remove", "essai", "--yes"])?;
    assert_eq!(removed.status.code(), Some(0), "{}", said(&removed));
    let gone = !data.join("extensions/essai").exists();
    fs::remove_dir_all(&data)?;
    assert!(gone);
    Ok(())
}

/// LE CRITÈRE : une adresse refusée, une source absente, un nom inconnu
/// ou une ligne fausse rendent 2.
#[test]
fn a_line_to_correct_exits_with_two() -> TestResult {
    let data = data("deux")?;
    let lines: [&[&str]; 5] = [
        &["install", "file:///tmp/depot"],
        &["install", "/nulle/part/svarog"],
        &["update", "inconnue"],
        &["remove", "inconnue", "--yes"],
        &["effacer"],
    ];
    for line in lines {
        let output = extension(&data, line)?;
        assert_eq!(output.status.code(), Some(2), "{line:?}: {}", said(&output));
    }
    fs::remove_dir_all(&data)?;
    Ok(())
}
