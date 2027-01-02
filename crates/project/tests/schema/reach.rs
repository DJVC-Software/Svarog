//! Chaque `$def` du schéma publié est-il atteint par un projet du corpus ?
//!
//! Pas par lecture du schéma — un `$ref` présent ne dit pas qu'un fichier
//! l'emprunte — mais en éteignant un `$def` à la fois : remplacé par `false`,
//! il refuse tout ce qui passe par lui. Si les treize fichiers valident encore,
//! aucun ne l'emprunte, et le corpus ne prouve rien de ce type.
//!
//! Ce que cette épreuve ne garde pas : une variante de chaîne que personne
//! n'écrit. Le `$def` d'une énumération est atteint dès qu'un fichier en porte
//! une seule variante ; les autres ne sont dans aucun fichier, et aucune
//! validation d'instance ne peut les juger. C'est `variants.rs` qui les tient,
//! contre `serde` et non contre le schéma.

use std::error::Error as StdError;

use serde_json::Value;

use crate::corpus;
use crate::validator::Validator;

type R<T> = Result<T, Box<dyn StdError>>;

/// T9 — aucun `$def` publié n'est un type que le corpus n'instancie pas.
///
/// Ajouter un `$def` qu'aucun projet n'atteint fait tomber l'épreuve : son
/// auteur doit étendre le corpus, ou dire pourquoi il ne peut pas.
#[test]
fn chaque_def_du_schema_est_atteint_par_un_projet_du_corpus() -> R<()> {
    let schema: Value = serde_json::from_str(crate::PUBLISHED)?;
    let names: Vec<String> = schema
        .get("$defs")
        .and_then(Value::as_object)
        .ok_or("le schéma publié n'a pas de $defs")?
        .keys()
        .cloned()
        .collect();
    let files: Vec<Value> = corpus::files()?
        .iter()
        .map(|(_, text)| serde_json::from_str(text))
        .collect::<Result<_, _>>()?;

    let mut unreached = Vec::new();
    for name in &names {
        let mut muted = schema.clone();
        // `false` refuse toute valeur : ce qui passait par ce `$def` échoue.
        muted["$defs"][name] = Value::Bool(false);
        let validator = Validator::of_value(muted)?;
        if files.iter().all(|file| validator.accepts_value(file)) {
            unreached.push(name.clone());
        }
    }
    assert!(
        unreached.is_empty(),
        "{} $def(s) qu'aucun projet du corpus n'atteint : {} — étendre le \
         corpus, ou dire ici pourquoi c'est impossible",
        unreached.len(),
        unreached.join(", ")
    );
    assert_eq!(names.len(), 93, "le nombre de $defs publiés a changé");
    Ok(())
}
