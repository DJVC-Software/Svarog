//! La fixture du schéma courant, `tests/fixtures/v<N>.svarog` : le projet
//! de référence tel qu'il s'écrit aujourd'hui, gardé égal par un test et
//! réécrit par un autre, à la main, après une montée de schéma. Les
//! fixtures des schémas passés ne se réécrivent jamais : ce qu'un logiciel
//! passé a écrit ne change plus, et `tests/migrations.rs` les migre toutes.

use std::fs;
use std::path::{Path, PathBuf};

use crate::domain::CURRENT_SCHEMA;
use crate::format::tests::{TestResult, reference};

fn current_fixture() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join(format!("tests/fixtures/v{CURRENT_SCHEMA}.svarog"))
}

/// Un schéma monté sans sa fixture échoue ici, la fixture manquant ; une
/// forme qui a changé sans monter le schéma aussi, la fixture différant —
/// et `write_the_current_schema_fixture` réécrit la fixture une fois la
/// migration écrite.
#[test]
fn the_current_schema_fixture_is_the_reference_project_as_written() -> TestResult {
    let path = current_fixture();
    let fixture =
        fs::read_to_string(&path).map_err(|error| format!("{} : {error}", path.display()))?;
    assert_eq!(fixture, reference()?.to_json()?, "{}", path.display());
    Ok(())
}

/// `cargo test -p svarog-project --lib -- --ignored write_the_current_schema_fixture`
#[test]
#[ignore = "réécrit tests/fixtures/v<CURRENT_SCHEMA>.svarog ; à lancer à la main après une montée de schéma"]
fn write_the_current_schema_fixture() -> TestResult {
    fs::write(current_fixture(), reference()?.to_json()?)?;
    Ok(())
}
