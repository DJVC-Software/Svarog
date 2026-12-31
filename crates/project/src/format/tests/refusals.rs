//! Ce que le lecteur refuse, et dans quels mots : une version de schéma
//! hors des bornes, une racine qui n'est pas un objet, un champ inconnu,
//! une règle de domaine violée par le fichier.
//!
//! Séparé de `tests.rs`, qui garde la forme écrite — l'instantané, l'ordre
//! des clés, l'aller-retour : ce qu'un fichier doit produire d'un côté, ce
//! qu'il ne doit pas produire de l'autre.

use crate::domain::Project;
use crate::error::Error;
use crate::format::tests::{MINIMAL, TestResult, reference, refused};

#[test]
fn from_json_refuses_a_newer_schema_before_reading_anything_else() -> TestResult {
    let json = reference()?.to_json()?;
    let newer = json.replacen(
        "\"schema_version\": 3,",
        "\"schema_version\": 999,\n  \"unknown\": true,",
        1,
    );
    assert_ne!(newer, json);
    let error = Project::from_json(&newer).err().ok_or("accepté")?;
    assert!(
        matches!(
            error,
            Error::SchemaTooNew {
                found: 999,
                supported: 3
            }
        ),
        "{error:?}"
    );
    assert_eq!(
        error.to_string(),
        "projet au schéma 999, ce logiciel lit jusqu'au schéma 3"
    );
    Ok(())
}

/// Le schéma compte à partir de 1 (ADR 0005) : un fichier au schéma 0
/// n'est pas un fichier du schéma 1 aux clés près, il est refusé par sa
/// version, comme un fichier trop récent.
#[test]
fn from_json_refuses_a_schema_version_below_one() -> TestResult {
    let zero = MINIMAL.replacen(r#""schema_version":3"#, r#""schema_version":0"#, 1);
    assert_ne!(zero, MINIMAL);
    let error = Project::from_json(&zero).err().ok_or("accepté")?;
    assert!(
        matches!(error, Error::SchemaBeforeFirst { found: 0 }),
        "{error:?}"
    );
    assert_eq!(
        error.to_string(),
        "projet au schéma 0, le premier schéma est 1"
    );
    Ok(())
}

#[test]
fn from_json_refuses_an_unknown_field_a_missing_version_and_a_domain_violation() -> TestResult {
    let json = reference()?.to_json()?;
    let extra = json.replacen(
        "\"schema_version\": 3,",
        "\"schema_version\": 3,\n  \"author\": \"x\",",
        1,
    );
    assert_ne!(extra, json);
    assert!(
        refused(&extra).starts_with("projet en JSON : unknown field `author`"),
        "{}",
        refused(&extra)
    );
    let unversioned = json.replacen("  \"schema_version\": 3,\n", "", 1);
    assert_ne!(unversioned, json);
    assert!(
        refused(&unversioned).starts_with("projet en JSON : missing field `schema_version`"),
        "{}",
        refused(&unversioned)
    );
    let entry = "\"target\": \"Сварог\"\n      }\n";
    let twice = json.replacen(
        entry,
        "\"target\": \"Сварог\"\n      },\n      {\n        \"source\": \"svarog\"\n      }\n",
        1,
    );
    assert_ne!(twice, json);
    assert!(
        refused(&twice)
            .starts_with("projet en JSON : terme « svarog » en double dans le glossaire"),
        "{} : la règle du domaine vaut pour un fichier",
        refused(&twice)
    );
    assert!(refused("{").starts_with("projet en JSON : EOF while parsing an object"));
    Ok(())
}

/// Deux graphies d'une même étiquette dans l'index des sous-titres sont
/// **deux clés JSON distinctes** : ni le texte ni une valeur intermédiaire
/// n'y voient un doublon, et pourtant `LanguageTag` les remet toutes deux
/// en `fr`. Sans refus, la dernière écraserait la première et le projet
/// rouvert aurait perdu une piste sans un mot.
///
/// **La mutation que ce test tue** : un `BTreeMap` relu par son
/// `Deserialize` ordinaire, c'est-à-dire la ligne de `Project::subtitles`
/// telle qu'elle était. Le fichier ci-dessous passerait alors, et
/// `from_json(…)?.subtitles.len()` vaudrait 1 pour deux pistes écrites.
/// Aucun autre test du dépôt ne le voit : `typing.rs` ne mesure la clé en
/// double que sur des champs de structure, jamais sur une carte.
#[test]
fn from_json_refuses_two_spellings_of_one_tag_in_the_subtitle_index() {
    let collapsed = MINIMAL.replacen(
        r#""subtitles":{}"#,
        r#""subtitles":{"fr":{"mode":"Sidecar"},"FR":{"mode":"Sidecar"}}"#,
        1,
    );
    assert_ne!(collapsed, MINIMAL);
    assert!(
        refused(&collapsed)
            .starts_with("projet en JSON : langue « fr » en double dans les sous-titres"),
        "{}",
        refused(&collapsed)
    );
    // Une seule des deux graphies passe, et se range sous la forme
    // conventionnelle : c'est la casse corrigée, pas la casse refusée.
    let single = MINIMAL.replacen(
        r#""subtitles":{}"#,
        r#""subtitles":{"FR":{"mode":"Sidecar"}}"#,
        1,
    );
    assert_eq!(refused(&single), "accepté", "{}", refused(&single));
}

/// Le refus dit ce que le texte n'est pas, sans nommer la structure par
/// laquelle le lecteur lit la version — ni pour un tableau d'un entier,
/// que serde typerait comme elle.
#[test]
fn from_json_refuses_a_root_that_is_not_an_object_in_its_own_words() -> TestResult {
    for text in ["[]", "[1]", "1", "\"x\"", "null", "true", " \n\t[1]"] {
        let error = Project::from_json(text).err().ok_or(text)?;
        assert!(matches!(error, Error::NotAnObject), "{text:?} : {error:?}");
        assert_eq!(
            error.to_string(),
            "projet en JSON : la racine n'est pas un objet",
            "{text:?}"
        );
    }
    // Un texte vide n'a pas de racine : c'est l'analyseur qui le dit.
    assert!(refused("").starts_with("projet en JSON : EOF while parsing a value"));
    assert!(refused(" \n\t{").starts_with("projet en JSON : EOF while parsing an object"));
    Ok(())
}
