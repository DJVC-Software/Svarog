//! Les codes de l'adaptateur devant les cinq tables de domaine : un code
//! est unique sur tout le serveur, tous domaines confondus (ADR 0007), et
//! ce garde-fou est le seul qui voie les deux côtés à la fois.

use std::collections::BTreeSet;
use std::error::Error as StdError;

use svarog_media::fixtures as media_fixtures;
use svarog_project::fixtures as project_fixtures;
use svarog_render::fixtures as render_fixtures;
use svarog_speech::fixtures as speech_fixtures;
use svarog_timeline::fixtures as timeline_fixtures;

use super::*;
use crate::error::ToolError;
use crate::testing::is_snake_case;

type TestResult = Result<(), Box<dyn StdError>>;

/// Les codes des cinq tables de domaine, réunis : ce que l'adaptateur
/// ne peut pas reprendre.
fn taken_by_a_domain() -> Result<BTreeSet<&'static str>, Box<dyn StdError>> {
    let mut codes = BTreeSet::new();
    for error in timeline_fixtures::errors()? {
        codes.insert(ToolError::from(error).code);
    }
    for error in project_fixtures::errors()? {
        codes.insert(ToolError::from(error).code);
    }
    for error in media_fixtures::errors()? {
        codes.insert(ToolError::from(error).code);
    }
    for error in render_fixtures::errors()? {
        codes.insert(ToolError::from(error).code);
    }
    for error in speech_fixtures::errors()? {
        codes.insert(ToolError::from(error).code);
    }
    Ok(codes)
}

/// Les codes que l'adaptateur partage, par choix, avec une table de
/// domaine : `timeout` dit la même attente cessée pour un appel et pour un
/// processus ffmpeg (`adapter/deadline.rs`).
const SHARED: [&str; 1] = [TIMEOUT];

/// Un partage se déclare et se vérifie : le code est bien celui d'une
/// table, sans quoi la liste ne garderait qu'une exception morte.
#[test]
fn every_shared_code_is_also_a_domain_code() -> TestResult {
    let taken = taken_by_a_domain()?;
    for code in SHARED {
        assert!(
            taken.contains(code),
            "code partagé « {code} » absent des domaines"
        );
    }
    Ok(())
}

/// Un refus de l'adaptateur sous le code d'une variante de domaine serait
/// deux refus que l'agent lirait pareil, et qui ne demandent pas la même
/// correction.
#[test]
fn no_adapter_code_is_already_taken_by_a_domain_table() -> TestResult {
    let taken = taken_by_a_domain()?;
    // Une boucle sur une liste vide n'affirme rien : les deux côtés sont
    // peuplés avant d'être comparés.
    assert!(!taken.is_empty());
    for code in CODES.into_iter().filter(|code| !SHARED.contains(code)) {
        assert!(
            !taken.contains(code),
            "code « {code} » déjà pris par une table de domaine"
        );
    }
    Ok(())
}

/// La forme que l'ADR impose à un code vaut pour l'adaptateur comme pour
/// un domaine, et deux codes de l'adaptateur ne se confondent pas non plus.
#[test]
fn every_adapter_code_is_snake_case_and_written_once() {
    let mut seen = BTreeSet::new();
    for code in CODES {
        assert!(is_snake_case(code), "code « {code} »");
        assert!(seen.insert(code), "code « {code} » en double");
    }
}
