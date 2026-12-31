//! Un dépôt dont la session ne garde pas ce qui y est entré
//! (`client/import.rs`) : un fichier la laisse douteuse, ou la sauvegarde
//! est refusée. La session se ferme sans sauvegarde, le projet est relu
//! dans une session neuve, et chaque fichier que le projet ne porte pas se
//! dit sous son nom, dans l'ordre du dépôt : ceux qui étaient entrés, ceux
//! que le serveur a refusés, ceux que la fenêtre n'a pas envoyés.
//!
//! Le bouchon est celui de `importing.rs`, qui importe tout fichier sauf
//! `dehors.mp4`, refusé hors des racines ; chaque épreuve n'y change que la
//! réponse qu'elle éprouve.

use serde_json::{Value, json};

use super::bench::{Bench, TestResult, outcome};
use super::importing::{dropped, importing, refused_outside, unchanged};
use super::stub::Reply;
use crate::domain::{Call, Delivery, Refusal, Said, Unimported};

/// Le refus `code` et `message`, tel que le serveur l'écrit.
fn refusal(code: &str, message: &str) -> Value {
    json!({ "code": code, "details": null, "message": message })
}

/// Le même, tel que la fenêtre le dit.
fn said(code: &str, message: &str) -> Said {
    Said::Refused(Refusal {
        code: code.to_owned(),
        message: message.to_owned(),
    })
}

/// Le fichier `name`, et ce qui est dit de lui.
fn told(name: &str, said: Said) -> Unimported {
    Unimported {
        name: name.to_owned(),
        said,
    }
}

/// Le projet relu dans une session neuve, tel que le fichier le porte, et
/// ce qui est dit de chaque fichier du dépôt qu'il ne porte pas.
fn reread_from_the_file(files: Vec<Unimported>) -> Result<Delivery, Box<dyn std::error::Error>> {
    Ok(Delivery::Wrote {
        said: Some(Said::Unimported(files)),
        scene: unchanged()?,
    })
}

/// La réponse de `media_import` ne se lit pas : on ne sait si `plan.mp4`
/// est entré. La session se ferme sans sauvegarde, `voix.wav` ne part
/// pas, et le projet est relu dans une session neuve ; `plan.mp4` se dit
/// « réponse inattendue », `voix.wav` « non envoyé ».
///
/// Les mutations qu'il tue, dans `client/import.rs` : la session douteuse
/// gardée, qui importe `voix.wav` puis sauvegarde ce que la réponse
/// illisible a peut-être écrit ; `voix.wav` tu.
#[test]
fn an_unreadable_import_closes_unsaved_and_rereads_in_a_fresh_session() -> TestResult {
    fn garbled(method: &str, params: &Value) -> Reply {
        match params["name"].as_str() {
            Some("media_import") => Reply::Result(json!({ "isError": false })),
            _ => importing(method, params),
        }
    }
    let mut bench = Bench::ready(garbled)?;
    let files = vec![dropped("plan.mp4"), dropped("voix.wav")];
    let expected = reread_from_the_file(vec![
        told("plan.mp4", Said::Unexpected),
        told("voix.wav", Said::Skipped),
    ])?;
    assert_eq!(bench.ask(Call::Import(files))?, expected);
    let sessions = [
        "project_open",
        "media_import",
        "project_close",
        "project_open",
        "timeline_inspect",
        "media_list",
        "project_close",
    ];
    assert_eq!(bench.asked(), sessions);
    Ok(())
}

/// Le refus d'un import fait, quand sa sauvegarde automatique ne s'écrit
/// pas.
const AUTOSAVE: (&str, &str) = ("unwritable", "écrire test.autosave.svarog : accès refusé");

/// `plan.mp4` entre ; `voix.wav` entre aussi, mais sa sauvegarde
/// automatique ne s'écrit pas, et la session est douteuse. Elle se ferme
/// sans sauvegarde, `clip.mp4` ne part pas, et le projet est relu dans une
/// session neuve : `plan.mp4`, que la fermeture a perdu, se dit « non
/// sauvegardé », `voix.wav` sous son refus, `clip.mp4` « non envoyé ».
///
/// La mutation qu'il tue, dans `client/import.rs` : ne nommer que les
/// fichiers qui n'étaient pas entrés, et `plan.mp4` se perd sans un mot.
#[test]
fn a_file_that_leaves_the_session_doubtful_names_each_file_the_drop_loses() -> TestResult {
    fn doubtful(method: &str, params: &Value) -> Reply {
        let path = params["arguments"]["path"].as_str().unwrap_or_default();
        match params["name"].as_str() {
            Some("media_import") if path.ends_with("voix.wav") => {
                outcome(&refusal(AUTOSAVE.0, AUTOSAVE.1), true)
            }
            _ => importing(method, params),
        }
    }
    let mut bench = Bench::ready(doubtful)?;
    let files = ["plan.mp4", "voix.wav", "clip.mp4"].map(dropped).to_vec();
    let expected = reread_from_the_file(vec![
        told("plan.mp4", Said::Unsaved),
        told("voix.wav", said(AUTOSAVE.0, AUTOSAVE.1)),
        told("clip.mp4", Said::Skipped),
    ])?;
    assert_eq!(bench.ask(Call::Import(files))?, expected);
    let sessions = [
        "project_open",
        "media_import",
        "media_import",
        "project_close",
        "project_open",
        "timeline_inspect",
        "media_list",
        "project_close",
    ];
    assert_eq!(bench.asked(), sessions);
    Ok(())
}

/// Le refus de `project_save` quand le fichier ne s'écrit pas.
const SAVE: (&str, &str) = ("unwritable", "écrire test.svarog : accès refusé");

/// `plan.mp4` entre, `dehors.mp4` est refusé, puis la sauvegarde est
/// refusée : la session se ferme sans sauvegarde, et le projet est relu
/// dans une session neuve. `plan.mp4`, perdu, se dit sous le refus de la
/// sauvegarde, `dehors.mp4` sous le sien, dans l'ordre du dépôt.
///
/// La mutation qu'il tue, dans `client/import.rs` : le refus de la
/// sauvegarde dit seul, qui tait `plan.mp4` et `dehors.mp4`.
#[test]
fn a_refused_save_names_each_dropped_file_it_leaves_out() -> TestResult {
    fn unsaved(method: &str, params: &Value) -> Reply {
        match params["name"].as_str() {
            Some("project_save") => outcome(&refusal(SAVE.0, SAVE.1), true),
            _ => importing(method, params),
        }
    }
    let mut bench = Bench::ready(unsaved)?;
    let files = vec![dropped("plan.mp4"), dropped("dehors.mp4")];
    let expected = reread_from_the_file(vec![
        told("plan.mp4", said(SAVE.0, SAVE.1)),
        refused_outside(),
    ])?;
    assert_eq!(bench.ask(Call::Import(files))?, expected);
    let sessions = [
        "project_open",
        "media_import",
        "media_import",
        "project_save",
        "project_close",
        "project_open",
        "timeline_inspect",
        "media_list",
        "project_close",
    ];
    assert_eq!(bench.asked(), sessions);
    Ok(())
}
