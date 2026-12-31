//! La garde des 300 lignes (SV-494, docs/INGENIERIE.md § 3.2) : aucun
//! fichier Rust du dépôt hors épreuves ne les dépasse, sauf les exceptions
//! nommées ci-dessous, chacune avec sa raison.
//!
//! Elle parcourt tout le dépôt, pas ce crate : elle loge ici parce que
//! `platform` ne dépend d'aucun domaine et se compile le premier, et que
//! `cargo nextest run --workspace` l'exécute donc à chaque vérification.
//! Les épreuves en sont exclues : les dossiers `tests/` et `testing/`, et
//! les fichiers `tests.rs`.

use std::error::Error as StdError;
use std::fs;
use std::path::{Path, PathBuf};

type TestResult = Result<(), Box<dyn StdError>>;

/// La borne de docs/INGENIERIE.md § 3.2.
const LIMIT: usize = 300;

/// Les fichiers qui dépassent encore, et pourquoi.
const EXCEPTIONS: [(&str, &str); 3] = [
    (
        "crates/project/src/error.rs",
        "SV-494 : une énumération publique d'un seul tenant ; la découper en \
         sous-familles enveloppées changerait l'API",
    ),
    (
        "crates/render/src/domain/error.rs",
        "SV-494 : une énumération publique d'un seul tenant ; la découper en \
         sous-familles enveloppées changerait l'API",
    ),
    (
        "crates/speech/src/error.rs",
        "SV-494 : une énumération publique d'un seul tenant ; la découper en \
         sous-familles enveloppées changerait l'API",
    ),
];

/// Les dossiers que le parcours ne descend pas : les produits de la
/// construction, et les épreuves.
const SKIPPED: [&str; 4] = ["target", "node_modules", "tests", "testing"];

#[test]
fn no_source_file_outside_the_exceptions_passes_300_lines() -> TestResult {
    let root = workspace()?;
    let long: Vec<String> = lengths(&root)?
        .into_iter()
        .filter(|(path, lines)| *lines > LIMIT && !excepted(path))
        .map(|(path, lines)| format!("{path} : {lines} lignes"))
        .collect();
    assert!(
        long.is_empty(),
        "au-delà de {LIMIT} lignes, à découper par responsabilité :\n{}",
        long.join("\n")
    );
    Ok(())
}

#[test]
fn every_exception_still_passes_300_lines() -> TestResult {
    let root = workspace()?;
    let lengths = lengths(&root)?;
    for (excepted, reason) in EXCEPTIONS {
        let lines = lengths
            .iter()
            .find(|(path, _)| path == excepted)
            .map(|(_, lines)| *lines);
        // Une exception sous la borne n'excuse plus rien : elle se retire.
        assert!(
            lines.is_some_and(|lines| lines > LIMIT),
            "{excepted} n'a plus à être une exception ({reason}) : {lines:?} lignes"
        );
    }
    Ok(())
}

/// La racine du dépôt, deux crans au-dessus de ce crate.
fn workspace() -> Result<PathBuf, Box<dyn StdError>> {
    let manifest = Path::new(env!("CARGO_MANIFEST_DIR"));
    let root = manifest.ancestors().nth(2).ok_or("crate hors du dépôt")?;
    Ok(root.to_path_buf())
}

fn excepted(path: &str) -> bool {
    EXCEPTIONS.iter().any(|(excepted, _)| *excepted == path)
}

/// Chaque fichier `.rs` sous `root` hors épreuves, son chemin relatif
/// écrit avec `/` sur tous les postes, et son nombre de lignes.
fn lengths(root: &Path) -> Result<Vec<(String, usize)>, Box<dyn StdError>> {
    let mut found = Vec::new();
    let mut pending = vec![root.to_path_buf()];
    while let Some(dir) = pending.pop() {
        for entry in fs::read_dir(&dir)? {
            let path = entry?.path();
            let name = path
                .file_name()
                .and_then(|name| name.to_str())
                .unwrap_or("");
            if path.is_dir() {
                if !name.starts_with('.') && !SKIPPED.contains(&name) {
                    pending.push(path);
                }
            } else if path.extension().is_some_and(|ext| ext == "rs") && name != "tests.rs" {
                let lines = fs::read_to_string(&path)?.lines().count();
                found.push((relative(root, &path)?, lines));
            }
        }
    }
    Ok(found)
}

fn relative(root: &Path, path: &Path) -> Result<String, Box<dyn StdError>> {
    let relative = path.strip_prefix(root)?;
    let parts: Vec<_> = relative.iter().map(|part| part.to_string_lossy()).collect();
    Ok(parts.join("/"))
}
