//! Chaque variante de [`Error`] passée par la table (`fixtures::errors`) :
//! un code non vide en `snake_case`, unique, le message tel quel ; aucun
//! chemin dans les détails ; et ce que nomment les refus qui nomment autre
//! chose qu'un fichier.

use std::collections::BTreeSet;
use std::error::Error as StdError;

use serde::de::Error as _;
use svarog_project::fixtures;
use svarog_timeline::Error as TimelineError;
use svarog_timeline::fixtures as timeline_fixtures;

use super::*;
use crate::testing::is_snake_case;

type TestResult = Result<(), Box<dyn StdError>>;

/// Combien de variantes la table porte. Le littéral est le garde-fou : le
/// dériver de ce que le code sous test lit ne garderait rien.
const VARIANTS: usize = 24;

/// Le rang d'une variante dans la table, par un `match` sans joker.
///
/// Ce que le compilateur tient déjà, c'est que `code` et `details` traitent
/// chaque variante ; ce qu'il ne tient pas, c'est que `fixtures::errors` en
/// porte une. Sans ce rang, une variante nouvelle traverserait la suite
/// entière sans y entrer : les tests d'unicité, de `snake_case` et de
/// message bouclent sur les exemplaires, et ne peuvent pas voir ce qui n'y
/// est pas. Une variante nouvelle ne compile donc pas sans son rang, et ne
/// passe pas sans son exemplaire.
fn rank(error: &Error) -> usize {
    match error {
        Error::Unreadable { .. } => 0,
        Error::Unwritable { .. } => 1,
        Error::Unremovable { .. } => 2,
        Error::Locked { .. } => 3,
        Error::NoProject => 4,
        Error::AlreadyOpen { .. } => 5,
        Error::MediaOutsideBounds => 17,
        Error::InvalidSubtitles { .. } => 18,
        Error::Command { .. } => 6,
        Error::Media { .. } => 7,
        Error::Json { .. } => 8,
        Error::NotAnObject => 9,
        Error::SchemaBeforeFirst { .. } => 10,
        Error::SchemaTooNew { .. } => 11,
        Error::Migration { .. } => 12,
        Error::OtioTime { .. } => 13,
        Error::OtioMisplaced { .. } => 14,
        Error::OtioRelativeMedia { .. } => 15,
        Error::OtioMediaPath { .. } => 16,
        Error::OtioInexactTime { .. } => 19,
        Error::OtioImportTime { .. } => 20,
        Error::OtioNotATimeline { .. } => 21,
        Error::OtioSchemaTooNew { .. } => 22,
        Error::OtioField { .. } => 23,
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
#[test]
fn every_variant_has_its_own_snake_case_code_and_keeps_its_message() -> TestResult {
    let mut codes = BTreeSet::new();
    for error in fixtures::errors()? {
        let message = error.to_string();
        let tool_error = ToolError::from(error);
        assert!(
            is_snake_case(tool_error.code),
            "code « {} »",
            tool_error.code
        );
        assert_eq!(tool_error.message, message);
        assert!(
            codes.insert(tool_error.code),
            "code « {} » déjà pris",
            tool_error.code
        );
    }
    Ok(())
}

/// Un code est unique sur tout le serveur, tous domaines confondus
/// (ADR 0007) : `timeline` a écrit sa table la première, celle-ci ne lui
/// reprend aucun mot.
#[test]
fn no_code_is_shared_with_the_table_written_first() -> TestResult {
    let mut codes = BTreeSet::new();
    for error in timeline_fixtures::errors()? {
        codes.insert(ToolError::from(error).code);
    }
    for error in fixtures::errors()? {
        let code = ToolError::from(error).code;
        assert!(
            !codes.contains(code),
            "code « {code} » déjà pris par timeline"
        );
    }
    Ok(())
}

/// Ce que `details` porte est ce que l'ADR 0007 y admet : un nombre, un
/// identifiant en chiffres, ou le refus enveloppé sous `source`. Un chemin
/// n'y entre donc pas — et les variantes de ce domaine en nomment presque
/// toutes un (docs/INGENIERIE.md § 7, SV-164).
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
/// identifiant en chiffres décimaux, ou le refus enveloppé.
fn admitted(name: &str, value: &Value) -> bool {
    match value {
        Value::Null | Value::Number(_) => true,
        Value::String(text) => text.bytes().all(|byte| byte.is_ascii_digit()),
        Value::Object(_) => name == "source",
        Value::Bool(_) | Value::Array(_) => false,
    }
}

/// Un verrou tenu ailleurs dit qui le tient : de quoi reconnaître son
/// propre processus, ou dire à l'utilisateur lequel fermer.
#[test]
fn a_held_lock_names_its_holder_as_decimal_strings() {
    let held = Error::Locked {
        by_pid: Some(4_242),
        since: Some(1_700_000_000),
    };
    assert_eq!(
        ToolError::from(held).details,
        Some(json!({ "by_pid": "4242", "since": "1700000000" }))
    );
}

/// La déclaration du fichier de verrou peut manquer ; le refus, lui, tient.
#[test]
fn a_lock_without_a_declaration_names_nobody() {
    let held = Error::Locked {
        by_pid: None,
        since: None,
    };
    assert_eq!(
        ToolError::from(held).details,
        Some(json!({ "by_pid": null, "since": null }))
    );
}

/// Un refus qui en enveloppe un autre porte l'enveloppé sous `source`, à la
/// même forme à trois champs : l'agent y lit le code de la règle violée.
#[test]
fn a_refused_command_carries_the_domain_refusal_as_a_tool_error() {
    let refusal = TimelineError::ZeroSpeed;
    let tool_error = ToolError::from(Error::Command {
        source: refusal.clone(),
    });
    assert_eq!(tool_error.code, "command");
    assert_eq!(
        tool_error.details,
        Some(json!({
            "source": {
                "code": "zero_speed",
                "message": refusal.to_string(),
                "details": null,
            },
        }))
    );
}

/// Un import refusé enveloppe le refus du domaine des médias, depuis que
/// sa table existe (SV-142) : `media` dit d'où vient le refus, `source`
/// dit lequel — c'est sur le second que l'agent corrige.
#[test]
fn a_refused_import_carries_the_media_refusal_as_a_tool_error() {
    let refusal = svarog_media::Error::NotFound {
        path: "clip.mp4".into(),
    };
    let message = refusal.to_string();
    let tool_error = ToolError::from(Error::Media { source: refusal });
    assert_eq!(tool_error.code, "media");
    assert_eq!(
        tool_error.details,
        Some(json!({
            "source": { "code": "not_found", "message": message, "details": null },
        }))
    );
}

/// La ligne fautive d'un `.srt` refusé est un nombre que l'agent compare
/// à ce qu'il a envoyé ; `null` quand le lecteur n'en situe aucune.
#[test]
fn a_refused_srt_names_the_faulty_line_as_a_number() {
    let refusal = Error::InvalidSubtitles {
        line: Some(3),
        reason: "numéro de sous-titre attendu".to_owned(),
    };
    assert_eq!(
        refusal.to_string(),
        "sous-titres : numéro de sous-titre attendu"
    );
    assert_eq!(ToolError::from(refusal).details, Some(json!({ "line": 3 })));
    let unlocated = Error::InvalidSubtitles {
        line: None,
        reason: "segment vide".to_owned(),
    };
    assert_eq!(
        ToolError::from(unlocated).details,
        Some(json!({ "line": null }))
    );
}

/// Les deux versions de schéma sont des nombres que l'agent compare, pas
/// des identifiants : elles restent des nombres.
#[test]
fn a_schema_from_the_future_names_both_versions() {
    let refusal = Error::SchemaTooNew {
        found: 9,
        supported: 1,
    };
    assert_eq!(
        ToolError::from(refusal).details,
        Some(json!({ "found": 9, "supported": 1 }))
    );
}

/// Un objet d'un texte OTIO refusé pour sa version de schéma rend les deux
/// mêmes nombres — OTIO versionne chaque schéma séparément, le refus est
/// prononcé objet par objet — et **rien d'autre** : ni le nom du schéma, ni la
/// place de l'objet dans le document, que le message porte.
#[test]
fn an_object_from_the_future_names_both_versions_and_nothing_else() {
    let refusal = Error::OtioSchemaTooNew {
        at: "tracks.children[0]".to_owned(),
        schema: "Clip".to_owned(),
        found: 3,
        supported: 2,
    };
    assert_eq!(
        ToolError::from(refusal).details,
        Some(json!({ "found": 3, "supported": 2 }))
    );
}

/// Ce que les deux autres refus de lecture nomment — le schéma d'une racine
/// qui n'est pas une timeline, la place du champ fautif dans le document —
/// reste dans leur message : `details` n'admet qu'un nombre, un identifiant en
/// chiffres ou le refus enveloppé (ADR 0007), et y ouvrir la chaîne libre
/// laisserait passer un jour un chemin du disque.
#[test]
fn the_other_import_refusals_keep_what_they_name_in_the_message() {
    let place = "tracks.children[0].children[1]";
    let refused = [
        (
            "Stack.1",
            Error::OtioNotATimeline {
                found: "Stack.1".to_owned(),
            },
        ),
        (
            place,
            Error::OtioField {
                at: place.to_owned(),
                source: serde_json::Error::custom("champ « source_range » manquant"),
            },
        ),
    ];
    for (named, refusal) in refused {
        let tool_error = ToolError::from(refusal);
        assert_eq!(tool_error.details, None, "{}", tool_error.code);
        assert!(tool_error.message.contains(named), "{}", tool_error.message);
    }
}
