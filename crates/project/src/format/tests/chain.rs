//! Le lecteur et les chaînes de migrations : la version jugée avant toute
//! étape, un fichier d'un schéma passé migré puis typé, et le même fichier
//! refusé quand l'étape manque.

use crate::domain::{CURRENT_SCHEMA, Project};
use crate::error::Error;
use crate::format::read;
use crate::format::tests::{MINIMAL_V1, TestResult, reference};
use crate::migrations::samples::{Poison, RenameTitle};
use crate::migrations::{self, Migration};

/// Un schéma trop récent est refusé par sa version avant que la chaîne ne
/// joue : une étape qui lirait ce schéma, et qui échoue dès qu'on
/// l'appelle, n'est pas appelée. La même étape mord sur un fichier que la
/// version laisse passer — la chaîne d'essai n'est pas contiguë, c'est
/// ce qui la rend jouable sur lui.
#[test]
fn read_refuses_a_newer_schema_before_calling_any_migration() -> TestResult {
    let poisoned: [&dyn Migration; 1] = [&Poison];
    let json = reference()?.to_json()?;
    let newer = json.replacen("\"schema_version\": 3,", "\"schema_version\": 999,", 1);
    assert_ne!(newer, json);
    let error = read::<Project>(&newer, &poisoned).err().ok_or("accepté")?;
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
    let error = read::<Project>(&json, &poisoned).err().ok_or("accepté")?;
    assert!(
        matches!(
            error,
            Error::Migration {
                from: 999,
                to: 1000,
                ..
            }
        ),
        "{error:?}"
    );
    assert_eq!(
        error.to_string(),
        "projet au schéma 999, migration vers le schéma 1000 : appelée"
    );
    Ok(())
}

/// Un fichier du schéma 1 — sans `subtitles` — se lit par la chaîne réelle
/// et arrive typé au schéma courant, la carte vide ; sans étape, le typage
/// refuse, faute de la clé qu'elle pose. C'est la migration du schéma 2
/// qui tombe ici si on la retire de la chaîne.
#[test]
fn read_migrates_a_past_schema_before_typing_it() -> TestResult {
    let project: Project = read(MINIMAL_V1, migrations::CHAIN)?;
    assert_eq!(project.schema_version(), CURRENT_SCHEMA);
    assert!(
        project.subtitles.is_empty(),
        "un fichier d'avant n'attachait aucun sous-titre"
    );
    let error = read::<Project>(MINIMAL_V1, &[]).err().ok_or("accepté")?;
    assert!(
        error
            .to_string()
            .starts_with("projet en JSON : missing field `subtitles`"),
        "{error}"
    );
    Ok(())
}

/// La chaîne réécrit le texte avant que les types ne le voient : une étape
/// d'essai qui renomme `metadata.title` en `metadata.name` fait disparaître
/// la clé que le typage seul refuse.
#[test]
fn a_step_rewrites_the_text_before_the_types_see_it() -> TestResult {
    let old = MINIMAL_V1.replacen(r#""name":"Vide""#, r#""title":"Vide""#, 1);
    assert_ne!(old, MINIMAL_V1);
    // `RenameTitle` va de 1 à 2 comme la vraie étape, et ne pose pas
    // `subtitles` : le texte migré est au schéma 2 moins cette clé-là, et
    // c'est elle — non plus `title` — que le typage nomme.
    let error = read::<Project>(&old, &[&RenameTitle])
        .err()
        .ok_or("accepté")?;
    assert!(
        error
            .to_string()
            .starts_with("projet en JSON : missing field `subtitles`"),
        "{error} : `title` a bien été renommé avant le typage"
    );
    let error = read::<Project>(&old, &[]).err().ok_or("accepté")?;
    assert!(
        error
            .to_string()
            .starts_with("projet en JSON : unknown field `title`"),
        "{error} : sans étape, le texte se type tel quel"
    );
    Ok(())
}
