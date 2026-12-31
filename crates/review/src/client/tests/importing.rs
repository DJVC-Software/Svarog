//! L'import d'un dépôt de fichiers (`client/import.rs`) : l'ordre exact de
//! ses requêtes, en attache enfant puis sur le serveur partagé, ce qu'il
//! dit de chaque fichier qui n'entre pas au projet, et ce qu'il attend du
//! serveur qui encode (`client/patience.rs`). Une session qui ne garde pas
//! ce qui y est entré est dans `spoiled.rs`.
//!
//! Le bouchon importe tout fichier sauf `dehors.mp4`, qu'il refuse comme le
//! serveur refuse un chemin hors de ses racines, et sa relecture rend le
//! projet de test tel qu'il était : seule la forme de l'échange s'éprouve
//! ici, la liste des médias relue l'est contre le vrai serveur
//! (`cmd/svarog-mcp/tests/review/shared_media.rs`).

use std::env;
use std::error::Error as StdError;
use std::path::Path;
use std::time::Duration;

use serde_json::{Value, json};

use super::bench::{ANSWER, Bench, TestResult, at_current_rank, like_main, outcome};
use super::stub::{Answers, Reply};
use super::writing::{page, scene_of};
use crate::domain::{Call, Delivery, Dropped, Refusal, Said, Scene, Unimported};

/// Ce que `media_import` rend d'un fichier importé.
pub(super) fn imported() -> Value {
    json!({
        "media_id": "10",
        "info": {
            "container": "wav", "duration": "2/1",
            "duration_display": "00:00:02.000", "streams": [],
        },
        "proxy_scheduled": false,
    })
}

/// Le refus d'un chemin hors des racines, tel que `media_import` l'écrit.
fn outside() -> Value {
    json!({
        "code": "path_outside_roots",
        "details": { "parameter": "path" },
        "message": "path : hors des racines autorisées",
    })
}

/// `media_import` refuse `dehors.mp4` et importe tout autre fichier ; la
/// sauvegarde aboutit.
pub(super) fn importing(method: &str, params: &Value) -> Reply {
    let path = params["arguments"]["path"].as_str().unwrap_or_default();
    match params["name"].as_str() {
        Some("media_import") if path.ends_with("dehors.mp4") => outcome(&outside(), true),
        Some("media_import") => outcome(&imported(), false),
        Some("project_save") => outcome(&json!({}), false),
        _ => like_main(method, params),
    }
}

/// Le fichier `name` du répertoire temporaire, déposé.
pub(super) fn dropped(name: &str) -> Dropped {
    Dropped::new(&env::temp_dir().join(name))
}

/// Les arguments de `media_import` pour le fichier `name` du répertoire
/// temporaire.
fn sent(name: &str) -> Result<Value, Box<dyn StdError>> {
    let path = env::temp_dir().join(name);
    Ok(json!({ "path": path.to_str().ok_or("chemin hors UTF-8")? }))
}

/// `dehors.mp4`, refusé hors des racines, sous son nom.
pub(super) fn refused_outside() -> Unimported {
    let refusal = Refusal {
        code: "path_outside_roots".to_owned(),
        message: "path : hors des racines autorisées".to_owned(),
    };
    Unimported {
        name: "dehors.mp4".to_owned(),
        said: Said::Refused(refusal),
    }
}

/// Le projet de test relu tel qu'il était.
pub(super) fn unchanged() -> Result<Scene, Box<dyn StdError>> {
    scene_of(page(|_| {})?)
}

/// Trois fichiers déposés : `plan.mp4` entre, `dehors.mp4` est refusé,
/// `brouillon.mp4`, relatif, ne part pas. Un `media_import` par fichier
/// qui part, dans l'ordre du dépôt, puis la sauvegarde, la relecture et la
/// fermeture, dans la même session ; les deux fichiers qui n'entrent pas
/// se disent sous leur nom.
///
/// Les mutations qu'il tue, dans `client/import.rs` : la suite arrêtée au
/// premier refus ; la sauvegarde oubliée, et l'import perdu à la
/// fermeture.
#[test]
fn each_dropped_file_is_imported_then_saved_and_reread_in_one_session() -> TestResult {
    let mut bench = Bench::ready(importing)?;
    let draft = Dropped::new(Path::new("brouillon.mp4"));
    let files = vec![dropped("plan.mp4"), dropped("dehors.mp4"), draft];
    let unsent = Unimported {
        name: "brouillon.mp4".to_owned(),
        said: Said::Unsent("chemin relatif"),
    };
    let expected = Delivery::Wrote {
        said: Some(Said::Unimported(vec![refused_outside(), unsent])),
        scene: unchanged()?,
    };
    assert_eq!(bench.ask(Call::Import(files))?, expected);
    let session = [
        "project_open",
        "media_import",
        "media_import",
        "project_save",
        "timeline_inspect",
        "media_list",
        "project_close",
    ];
    assert_eq!(bench.asked(), session);
    let paths = [sent("plan.mp4")?, sent("dehors.mp4")?];
    assert_eq!(bench.arguments("media_import"), paths);
    Ok(())
}

/// Seul `dehors.mp4`, refusé hors des racines avant d'atteindre l'index :
/// rien n'est entré, et rien n'est sauvegardé.
///
/// La mutation qu'il tue, dans `client/import.rs` : la sauvegarde envoyée
/// quoi qu'il soit entré, qui réécrit le fichier pour rien.
#[test]
fn a_drop_where_no_file_enters_saves_nothing() -> TestResult {
    let mut bench = Bench::ready(importing)?;
    let expected = Delivery::Wrote {
        said: Some(Said::Unimported(vec![refused_outside()])),
        scene: unchanged()?,
    };
    let delivered = bench.ask(Call::Import(vec![dropped("dehors.mp4")]))?;
    assert_eq!(delivered, expected);
    let session = [
        "project_open",
        "media_import",
        "timeline_inspect",
        "media_list",
        "project_close",
    ];
    assert_eq!(bench.asked(), session);
    Ok(())
}

/// Le message du refus de `media_import` quand la vignette de `casse.mp4`
/// tombe sur son délai, le média déjà indexé.
const UNTHUMBNAILED: &str =
    "importer un média : importer le média casse.mp4 : lire le média casse.mp4 : délai dépassé";

/// `casse.mp4` refusé en `media`, sa vignette tombée sur son délai : le
/// média, indexé avant elle, est resté à l'index de la session, que la
/// relecture montre. Le projet est sauvegardé avant d'être relu, et le
/// fichier porte ce que la fenêtre montre.
///
/// La mutation qu'il tue, dans `client/import.rs` : le refus en `media`
/// tenu pour sans effet, et la session fermée sans sauvegarde sur un média
/// que sa relecture a montré.
#[test]
fn a_refusal_that_may_follow_the_indexing_is_saved_before_the_reread() -> TestResult {
    fn unthumbnailed(method: &str, params: &Value) -> Reply {
        let refusal = json!({ "code": "media", "details": null, "message": UNTHUMBNAILED });
        match params["name"].as_str() {
            Some("media_import") => outcome(&refusal, true),
            _ => importing(method, params),
        }
    }
    let mut bench = Bench::ready(unthumbnailed)?;
    let refusal = Refusal {
        code: "media".to_owned(),
        message: UNTHUMBNAILED.to_owned(),
    };
    let broken = Unimported {
        name: "casse.mp4".to_owned(),
        said: Said::Refused(refusal),
    };
    let expected = Delivery::Wrote {
        said: Some(Said::Unimported(vec![broken])),
        scene: unchanged()?,
    };
    let delivered = bench.ask(Call::Import(vec![dropped("casse.mp4")]))?;
    assert_eq!(delivered, expected);
    let session = [
        "project_open",
        "media_import",
        "project_save",
        "timeline_inspect",
        "media_list",
        "project_close",
    ];
    assert_eq!(bench.asked(), session);
    Ok(())
}

/// `media_import` répond une seconde après le délai de l'attache, le temps
/// que le serveur encode un proxy : le serveur, vivant, n'est pas perdu, et
/// le dépôt est sauvegardé puis relu.
///
/// La mutation qu'il tue, dans `client/patience.rs` : l'import tenu au
/// délai de l'attache, qui tient le serveur pour perdu au milieu de
/// l'import, avant `project_save`.
#[test]
fn an_import_longer_than_the_patience_of_the_attach_is_awaited() -> TestResult {
    fn encoding(method: &str, params: &Value) -> Reply {
        match params["name"].as_str() {
            Some("media_import") => {
                let imported = Box::new(outcome(&imported(), false));
                Reply::Late(ANSWER + Duration::from_secs(1), imported)
            }
            _ => importing(method, params),
        }
    }
    let mut bench = Bench::ready(encoding)?;
    let expected = Delivery::Wrote {
        said: None,
        scene: unchanged()?,
    };
    let delivered = bench.ask(Call::Import(vec![dropped("plan.mp4")]))?;
    assert_eq!(delivered, expected);
    let session = [
        "project_open",
        "media_import",
        "project_save",
        "timeline_inspect",
        "media_list",
        "project_close",
    ];
    assert_eq!(bench.asked(), session);
    Ok(())
}

/// Sur le serveur partagé : un `media_import` par fichier, puis la
/// relecture de la ressource ; ni ouverture, ni sauvegarde, ni fermeture.
///
/// La mutation qu'il tue, dans `client/import.rs` : la relecture faite par
/// pages, comme en attache enfant, que suit un `project_close` qui
/// fermerait le projet de l'agent.
#[test]
fn a_shared_import_imports_then_rereads_without_opening_saving_or_closing() -> TestResult {
    let mut bench = Bench::shared(Answers::Each(importing), None)?;
    let files = vec![dropped("plan.mp4"), dropped("dehors.mp4")];
    let expected = Delivery::Wrote {
        said: Some(Said::Unimported(vec![refused_outside()])),
        scene: scene_of(at_current_rank(page(|_| {})?)?)?,
    };
    assert_eq!(bench.ask(Call::Import(files))?, expected);
    let session = ["media_import", "media_import", "resources/read"];
    assert_eq!(bench.asked(), session);
    Ok(())
}
