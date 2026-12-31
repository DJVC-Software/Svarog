//! La chaîne : contiguë du premier schéma au courant, jouée depuis la
//! version du fichier, `schema_version` réécrite à chaque étape, arrêtée
//! par la première étape qui échoue, et sans effet depuis le bout.

use serde_json::json;

use crate::domain::{CURRENT_SCHEMA, FIRST_SCHEMA};
use crate::migrations::samples::{AddFlag, Poison, RenameTitle};

use super::*;

/// La chaîne couvre `[first, last]` sans trou ni saut : chaque étape part
/// de là où la précédente arrive, et monte d'un.
fn covers(chain: &[&dyn Migration], first: u32, last: u32) -> bool {
    let mut next = first;
    for step in chain {
        if step.from() != next || step.to() != next + 1 {
            return false;
        }
        next = step.to();
    }
    next == last
}

/// Une montée de `CURRENT_SCHEMA` sans sa migration, ou une migration qui
/// saute un schéma, échoue ici : c'est la règle « jamais on verra ».
#[test]
fn the_chain_is_contiguous_from_the_first_schema_to_the_current_one() {
    assert!(covers(CHAIN, FIRST_SCHEMA, CURRENT_SCHEMA));
}

/// Saute le schéma 2 : ce que `covers` doit refuser.
struct Jump;

impl Migration for Jump {
    fn from(&self) -> u32 {
        1
    }

    fn to(&self) -> u32 {
        3
    }

    fn apply(&self, value: Value) -> Result<Value, Error> {
        AddFlag.apply(value)
    }
}

/// Le garde-fou peut tomber : un saut, un trou, un mauvais bout, une
/// chaîne vide qui devrait monter.
#[test]
fn covers_refuses_a_gap_a_jump_a_wrong_end_and_an_empty_chain_that_should_climb() {
    assert!(covers(&[], 1, 1));
    assert!(covers(&[&RenameTitle], 1, 2));
    assert!(covers(&[&RenameTitle, &AddFlag], 1, 3));
    assert!(!covers(&[], 1, 2), "vide, mais 2 attendu");
    assert!(!covers(&[&AddFlag], 1, 3), "part de 2, pas de 1");
    assert!(!covers(&[&RenameTitle], 1, 3), "s'arrête à 2");
    assert!(!covers(&[&AddFlag, &RenameTitle], 1, 3), "dans le désordre");
    assert!(!covers(&[&Jump], 1, 3), "saute le schéma 2");
}

/// Rien à jouer depuis le bout de la chaîne ou au-delà, ni depuis la vraie
/// chaîne, vide ; une étape à partir de la version du fichier, si.
#[test]
fn pending_says_whether_a_step_starts_at_or_after_the_file_version() {
    let chain: [&dyn Migration; 2] = [&RenameTitle, &AddFlag];
    assert!(pending(&chain, 1));
    assert!(pending(&chain, 2));
    assert!(!pending(&chain, 3));
    assert!(!pending(&chain, 4));
    assert!(
        pending(CHAIN, FIRST_SCHEMA),
        "la vraie chaîne a une étape à jouer sur un fichier du premier schéma"
    );
    assert!(
        !pending(CHAIN, CURRENT_SCHEMA),
        "un fichier du schéma courant ne passe pas par la valeur brute"
    );
    assert!(pending(&[&Poison], 1), "999 est devant 1");
}

#[test]
fn migrate_plays_every_step_from_the_file_version_and_stamps_each_one() -> Result<(), Error> {
    let chain: [&dyn Migration; 2] = [&RenameTitle, &AddFlag];
    let from_one = migrate(
        json!({"schema_version": 1, "metadata": {"title": "x"}}),
        1,
        &chain,
    )?;
    assert_eq!(
        from_one,
        json!({"schema_version": 3, "metadata": {"name": "x"}, "flag": true})
    );
    let from_two = migrate(
        json!({"schema_version": 2, "metadata": {"name": "x"}}),
        2,
        &chain,
    )?;
    assert_eq!(
        from_two,
        json!({"schema_version": 3, "metadata": {"name": "x"}, "flag": true})
    );
    Ok(())
}

/// Un fichier au bout de la chaîne, ou au-delà, n'est pas touché : ni sa
/// forme, ni sa version.
#[test]
fn migrate_from_the_end_of_the_chain_or_beyond_touches_nothing() -> Result<(), Error> {
    let chain: [&dyn Migration; 2] = [&RenameTitle, &AddFlag];
    let current = json!({"schema_version": 3, "metadata": {"title": "gardé"}});
    assert_eq!(migrate(current.clone(), 3, &chain)?, current);
    assert_eq!(migrate(current.clone(), 4, &chain)?, current);
    let real = json!({"schema_version": 2, "metadata": {"title": "gardé"}});
    assert_eq!(
        migrate(real.clone(), CURRENT_SCHEMA, CHAIN)?,
        real,
        "la vraie chaîne s’arrête au schéma courant"
    );
    Ok(())
}

#[test]
fn migrate_stops_at_a_step_that_fails_and_names_it() {
    let error = migrate(json!({"schema_version": 999}), 999, &[&Poison]).err();
    assert!(
        matches!(
            error,
            Some(Error::Migration {
                from: 999,
                to: 1000,
                ..
            })
        ),
        "{error:?}"
    );
    let error = migrate(json!({"schema_version": 1}), 1, &[&RenameTitle]).err();
    assert_eq!(
        error.map(|error| error.to_string()),
        Some(
            "projet au schéma 1, migration vers le schéma 2 : missing field `metadata`".to_owned()
        )
    );
}

/// Une étape qui ne rend pas un objet n'a pas de version à porter ; le
/// typage refusera la racine, pas la chaîne.
#[test]
fn stamp_writes_the_version_on_an_object_and_leaves_anything_else_alone() {
    let mut object = json!({"schema_version": 1, "a": 0});
    stamp(&mut object, 2);
    assert_eq!(object, json!({"schema_version": 2, "a": 0}));
    let mut array = json!([1]);
    stamp(&mut array, 2);
    assert_eq!(array, json!([1]));
}
