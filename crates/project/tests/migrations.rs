//! Les fixtures par version (ADR 0005) : un fichier `.svarog` par schéma,
//! du premier au courant, dans `tests/fixtures/`, les seuls JSON versionnés
//! du dépôt. Chacun se lit par `Project::from_json`, arrive au schéma
//! courant par la chaîne des migrations, et sa timeline ne viole rien. Une
//! fixture qui manque — un schéma monté sans elle — ou une de trop, et le
//! test le dit ; le refus d'un schéma trop récent tient sur chacune,
//! réécrite à 999.
//!
//! Celle du schéma courant est le projet de référence tel qu'il s'écrit
//! aujourd'hui (`src/format/tests/fixture.rs` la garde égale) ; les autres
//! sont gelées : ce qu'un logiciel passé a écrit ne change plus.

use std::collections::BTreeMap;
use std::error::Error as StdError;
use std::fs;
use std::path::Path;

use svarog_project::{CURRENT_SCHEMA, Error, Project};

type TestResult = Result<(), Box<dyn StdError>>;

/// `v<N>.svarog` de `tests/fixtures/`, par schéma. Un autre nom est une
/// faute : rien d'autre ne vit là.
fn fixtures() -> Result<BTreeMap<u32, String>, Box<dyn StdError>> {
    let dir = Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/fixtures");
    let mut found = BTreeMap::new();
    for entry in fs::read_dir(&dir)? {
        let path = entry?.path();
        let name = path
            .file_name()
            .and_then(|name| name.to_str())
            .ok_or_else(|| format!("{} : nom illisible", path.display()))?;
        let version: u32 = name
            .strip_prefix('v')
            .and_then(|rest| rest.strip_suffix(".svarog"))
            .ok_or_else(|| format!("{name} : pas une fixture v<N>.svarog"))?
            .parse()?;
        found.insert(version, fs::read_to_string(&path)?);
    }
    Ok(found)
}

/// Un schéma monté sans sa fixture, ou une fixture d'un schéma qui
/// n'existe pas, échoue ici.
#[test]
fn there_is_one_fixture_per_schema_from_the_first_to_the_current() -> TestResult {
    let versions: Vec<u32> = fixtures()?.into_keys().collect();
    assert_eq!(versions, (1..=CURRENT_SCHEMA).collect::<Vec<u32>>());
    Ok(())
}

/// Le schéma courant est écrit en littéral, pas lu dans `CURRENT_SCHEMA` :
/// la constante que le lecteur lit ne vérifie rien. Une montée de schéma
/// le monte ici aussi, avec la migration et la fixture.
#[test]
fn every_fixture_reads_migrates_to_the_current_schema_and_its_timeline_is_valid() -> TestResult {
    for (version, text) in fixtures()? {
        let project = Project::from_json(&text).map_err(|error| format!("v{version} : {error}"))?;
        assert_eq!(project.schema_version(), 2, "v{version}");
        let violations = project.timeline.validate();
        assert!(violations.is_empty(), "v{version} : {violations:?}");
        let written = project.to_json()?;
        let head = "{\n  \"schema_version\": 2,\n";
        assert!(written.starts_with(head), "v{version} : {written}");
        Project::from_json(&written).map_err(|error| format!("v{version} réécrite : {error}"))?;
    }
    Ok(())
}

/// Un fichier d'un schéma passé arrive au schéma courant avec un index de
/// sous-titres **vide** : c'est la seule lecture de ce qu'il disait, et
/// c'est l'étape du schéma 2 qui la pose (`src/migrations/subtitles.rs`).
#[test]
fn a_schema_1_fixture_arrives_with_an_empty_subtitle_index() -> TestResult {
    let text = fixtures()?.remove(&1).ok_or("pas de fixture v1")?;
    let project = Project::from_json(&text)?;
    assert_eq!(project.schema_version(), 2);
    assert!(project.subtitles.is_empty());
    Ok(())
}

/// Une borne hors trame d'un fichier écrit au schéma 1, avant SV-266,
/// traverse l'étape du schéma 2 sans être calée : une migration transforme
/// une forme, jamais une valeur (le journal des tickets § SV-266), et
/// la relecture nomme la borne au lieu de la refuser.
#[test]
fn an_off_frame_bound_of_schema_1_crosses_the_migration_untouched() -> TestResult {
    let text = fixtures()?.remove(&1).ok_or("pas de fixture v1")?;
    // La fixture est à 25 i/s : 41/20 s vaut 51,25 trames. Le second clip
    // de la piste vidéo y commence, et finit en 101/20 s.
    let forged = text.replacen("\"position\": \"2/1\"", "\"position\": \"41/20\"", 1);
    assert_ne!(forged, text);
    let project = Project::from_json(&forged)?;
    assert_eq!(project.schema_version(), 2);
    assert!(project.to_json()?.contains("\"position\": \"41/20\""));
    let violations = project.timeline.validate();
    let messages: Vec<String> = violations.iter().map(ToString::to_string).collect();
    assert_eq!(
        messages,
        [
            "piste TrackId(0) : 41/20 s hors trame : trame précédente 51/25 s à 25/1 i/s",
            "piste TrackId(0) : 101/20 s hors trame : trame précédente 126/25 s à 25/1 i/s",
        ]
    );
    Ok(())
}

/// Le refus d'un schéma plus récent tient, par la version, sur chaque
/// fixture : c'est la première chose que le lecteur juge.
#[test]
fn every_fixture_rewritten_to_schema_999_is_refused_by_its_version() -> TestResult {
    for (version, text) in fixtures()? {
        let newer = text.replacen(
            &format!("\"schema_version\": {version},"),
            "\"schema_version\": 999,",
            1,
        );
        assert_ne!(newer, text, "v{version}");
        let error = Project::from_json(&newer)
            .err()
            .ok_or_else(|| format!("v{version} à 999 acceptée"))?;
        assert!(
            matches!(error, Error::SchemaTooNew { found: 999, .. }),
            "v{version} : {error:?}"
        );
    }
    Ok(())
}
