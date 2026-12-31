//! Chaque variante de [`Error`] passée par la table (`fixtures::errors`) :
//! un code non vide en `snake_case`, unique, le message tel quel ; aucun
//! chemin dans les détails ; et ce que nomment les refus qui nomment autre
//! chose qu'un fichier.

use std::collections::BTreeSet;
use std::error::Error as StdError;
use std::path::PathBuf;

use serde_json::Map;
use svarog_media::fixtures;
use svarog_project::fixtures as project_fixtures;
use svarog_timeline::Error as TimelineError;
use svarog_timeline::fixtures as timeline_fixtures;

use super::*;
use crate::testing::is_snake_case;

type TestResult = Result<(), Box<dyn StdError>>;

mod secrecy;

/// Combien de variantes la table porte. Le littéral est le garde-fou : le
/// dériver de ce que le code sous test lit ne garderait rien.
const VARIANTS: usize = 12;

/// Le rang d'une variante dans la table, par un `match` sans joker.
///
/// Ce que le compilateur tient déjà, c'est que `code` et `details` traitent
/// chaque variante ; ce qu'il ne tient pas, c'est que `fixtures::errors` en
/// porte une. Sans ce rang, une variante nouvelle traverserait la suite
/// entière sans y entrer : les tests d'unicité, de `snake_case` et de
/// message bouclent sur les exemplaires, et ne peuvent pas voir ce qui n'y
/// est pas.
fn rank(error: &Error) -> usize {
    match error {
        Error::NotFound { .. } => 0,
        Error::Unreadable { .. } => 1,
        Error::Unsupported { .. } => 2,
        Error::Timeout { .. } => 3,
        Error::FingerprintMismatch { .. } => 4,
        Error::UnknownMedia { .. } => 5,
        Error::IdsExhausted { .. } => 6,
        Error::FrameSize { .. } => 7,
        Error::Unwritable { .. } => 8,
        Error::Import { .. } => 9,
        Error::Referenced { .. } => 10,
        Error::SequenceGap { .. } => 11,
    }
}

/// La table se prouve exhaustive sur les exemplaires, et pas seulement sur
/// les `match` de `code` et de `details` : `fixtures::errors` porte chaque
/// variante, une fois, et rien d'autre.
#[test]
fn the_samples_carry_every_variant_exactly_once() -> TestResult {
    let ranks: Vec<usize> = fixtures::errors()?.iter().map(rank).collect();
    let distinct: BTreeSet<usize> = ranks.iter().copied().collect();
    assert_eq!(ranks.len(), VARIANTS, "{ranks:?}");
    let expected: BTreeSet<usize> = (0..VARIANTS).collect();
    assert_eq!(
        distinct, expected,
        "une variante en double ou absente : {ranks:?}"
    );
    Ok(())
}

/// Un exemplaire par variante, donc un code par exemplaire : deux
/// exemplaires sous le même code seraient deux refus que l'agent ne
/// distinguerait pas.
///
/// Le message est celui du domaine pour toutes les variantes sauf une,
/// dite par un `match` sans joker : [`Error::Unwritable`] nomme un chemin
/// du serveur, et SV-164 le lui retire (voir `error/media.rs`).
#[test]
fn every_variant_has_its_own_snake_case_code_and_keeps_its_message() -> TestResult {
    let mut codes = BTreeSet::new();
    for error in fixtures::errors()? {
        let rewritten = matches!(error, Error::Unwritable { .. });
        let message = error.to_string();
        let tool_error = ToolError::from(error);
        assert!(
            is_snake_case(tool_error.code),
            "code « {} »",
            tool_error.code
        );
        if rewritten {
            assert_ne!(tool_error.message, message);
        } else {
            assert_eq!(tool_error.message, message);
        }
        assert!(
            codes.insert(tool_error.code),
            "code « {} » déjà pris",
            tool_error.code
        );
    }
    Ok(())
}

/// Un code est unique sur tout le serveur, tous domaines confondus
/// (ADR 0007) : `timeline` et `project` ont écrit leurs tables avant
/// celle-ci, qui ne leur reprend aucun mot.
#[test]
fn no_code_is_shared_with_the_tables_written_first() -> TestResult {
    let mut codes = BTreeSet::new();
    for error in timeline_fixtures::errors()? {
        codes.insert(ToolError::from(error).code);
    }
    for error in project_fixtures::errors()? {
        codes.insert(ToolError::from(error).code);
    }
    for error in fixtures::errors()? {
        let code = ToolError::from(error).code;
        assert!(
            !codes.contains(code),
            "code « {code} » déjà pris par une table écrite avant"
        );
    }
    Ok(())
}

/// Les quatre variantes dont une table écrite avant porte déjà le nom
/// s'écrivent avec leur domaine devant, et elles seules : un code
/// qualifié sans nécessité coûterait six caractères à chaque refus, et la
/// règle ne se lirait plus.
#[test]
fn only_the_variants_named_by_an_earlier_table_carry_their_domain() -> TestResult {
    let mut taken = BTreeSet::new();
    for error in timeline_fixtures::errors()? {
        taken.insert(ToolError::from(error).code.to_owned());
    }
    for error in project_fixtures::errors()? {
        taken.insert(ToolError::from(error).code.to_owned());
    }
    for error in fixtures::errors()? {
        let code = ToolError::from(error).code;
        let bare = code.strip_prefix("media_");
        match bare {
            Some(bare) => assert!(taken.contains(bare), "« {code} » qualifié sans homonyme"),
            None => assert!(
                !taken.contains(&format!("media_{code}")),
                "« {code} » qualifié et nu à la fois"
            ),
        }
    }
    Ok(())
}

/// Ce que `details` porte est ce que l'ADR 0007 y admet : un nombre, un
/// identifiant en chiffres, ou le refus enveloppé sous `source`. Un chemin
/// n'y entre donc pas — et toutes les variantes de ce domaine en nomment
/// un (docs/INGENIERIE.md § 7, SV-164).
#[test]
fn details_carry_only_numbers_identifiers_and_the_wrapped_refusal() -> TestResult {
    for error in fixtures::errors()? {
        let Some(details) = ToolError::from(error).details else {
            continue;
        };
        let fields = details
            .as_object()
            .ok_or_else(|| format!("détails hors objet : {details}"))?;
        for (name, value) in fields {
            assert!(admitted(name, value), "{name} = {value}");
        }
    }
    Ok(())
}

/// Un champ de `details` dans la forme de l'ADR : un nombre, `null`, un
/// identifiant en chiffres décimaux — jamais vide, `""` n'est l'écriture
/// d'aucun entier —, ou le refus enveloppé, relu lui aussi.
fn admitted(name: &str, value: &Value) -> bool {
    match value {
        Value::Null | Value::Number(_) => true,
        Value::String(text) => !text.is_empty() && text.bytes().all(|byte| byte.is_ascii_digit()),
        Value::Object(fields) => name == "source" && wrapped(fields),
        Value::Bool(_) | Value::Array(_) => false,
    }
}

/// Le refus enveloppé sous `source` : la même forme à trois champs que
/// celui qui le porte (ADR 0007), et des détails eux-mêmes admis. Le nom
/// du champ ne suffit pas à dire qu'un objet est un refus.
fn wrapped(fields: &Map<String, Value>) -> bool {
    let named: BTreeSet<&str> = fields.keys().map(String::as_str).collect();
    if named != BTreeSet::from(["code", "message", "details"]) {
        return false;
    }
    let code = fields["code"].as_str().is_some_and(is_snake_case);
    let message = fields["message"]
        .as_str()
        .is_some_and(|text| !text.is_empty());
    let details = match &fields["details"] {
        Value::Null => true,
        Value::Object(inner) => inner.iter().all(|(name, value)| admitted(name, value)),
        _ => false,
    };
    code && message && details
}

/// Le garde-fou lui-même, sur ce qu'il laissait passer : une chaîne vide
/// (`"".bytes().all(…)` vaut `true`) et un objet quelconque nommé
/// `source`. Un audit qui n'attrape rien n'audite rien.
#[test]
fn the_guard_refuses_an_empty_identifier_and_a_malformed_wrapped_refusal() {
    let refusal = json!({ "code": "not_found", "message": "fichier absent", "details": null });
    assert!(admitted("id", &json!("12")));
    assert!(!admitted("id", &json!("")));
    assert!(admitted("source", &refusal));
    assert!(!admitted("other", &refusal));
    assert!(!admitted("source", &json!({ "code": "not_found" })));
    assert!(!admitted(
        "source",
        &json!({ "code": "", "message": "x", "details": null })
    ));
    assert!(!admitted(
        "source",
        &json!({ "code": "not_found", "message": "x", "details": { "path": "clip.mp4" } })
    ));
}

/// Un import qui échoue porte ce qui l'a fait échouer sous `source`, à la
/// même forme à trois champs : l'agent lit `import`, puis le code du refus
/// qui l'a empêché — et c'est celui-là qui lui dit quoi corriger.
#[test]
fn a_failed_import_carries_the_refusal_that_stopped_it() {
    let missing = Error::NotFound {
        path: "clip.mp4".into(),
    };
    let message = missing.to_string();
    let refused = ToolError::from(Error::Import {
        path: "clip.mp4".into(),
        source: Box::new(missing),
    });
    assert_eq!(refused.code, "import");
    assert_eq!(
        refused.details,
        Some(json!({
            "source": { "code": "not_found", "message": message, "details": null },
        }))
    );
}

/// Le générateur épuisé vient du domaine du temps : son refus voyage
/// entier, sous son propre code.
#[test]
fn an_exhausted_generator_carries_the_time_domain_refusal() {
    let refusal = TimelineError::IdsExhausted;
    let refused = ToolError::from(Error::IdsExhausted {
        path: "clip.mp4".into(),
        source: refusal.clone(),
    });
    assert_eq!(refused.code, "media_ids_exhausted");
    assert_eq!(
        refused.details,
        Some(json!({
            "source": {
                "code": "ids_exhausted",
                "message": refusal.to_string(),
                "details": null,
            },
        }))
    );
}

/// Une trame de la mauvaise longueur nomme deux comptes d'octets : des
/// nombres que l'agent compare, pas des identifiants.
#[test]
fn a_gap_in_an_image_sequence_names_the_missing_number() {
    let error = ToolError::from(Error::SequenceGap {
        path: PathBuf::from("frames/%05d.png"),
        missing: 17,
    });
    assert_eq!(error.code, "sequence_gap");
    assert_eq!(error.details, Some(json!({ "missing": 17 })));
}

#[test]
fn a_frame_of_the_wrong_length_names_both_byte_counts() {
    let refused = ToolError::from(Error::FrameSize {
        expected: 8_294_400,
        found: 8_294_396,
    });
    assert_eq!(refused.code, "frame_size");
    assert_eq!(
        refused.details,
        Some(json!({ "expected": 8_294_400, "found": 8_294_396 }))
    );
}
