//! Une écriture dont la session ne dit plus ce que le fichier porte
//! (`client/write.rs`) : la sauvegarde refusée, la réponse de l'opération
//! illisible, ou l'opération faite et sa sauvegarde automatique refusée.
//! La session se ferme sans sauvegarde, et le projet est relu dans une
//! session neuve.
//!
//! Le bouchon y tient deux états, comme le serveur : tant que la session
//! qui a écrit est ouverte, sa timeline porte plan3 déplacé ; une fois
//! fermée, le fichier porte le projet de test tel qu'il était. Une
//! relecture faite dans la session qui a écrit rendrait plan3 déplacé, un
//! état que la fermeture a perdu.

use serde_json::{Value, json};

use super::bench::{Bench, TestResult, like_main, outcome};
use super::reading::no_project;
use super::stub::{Reply, Seeing};
use super::writing::{after, edited, move_plan3, moved, page, scene_of, served};
use crate::domain::{Call, Delivery, Refusal, Said};

/// La timeline d'après l'opération tant que la session qui l'a faite
/// reste ouverte, celle du fichier ensuite.
fn timeline(method: &str, params: &Value, seen: &[(String, Value)]) -> Reply {
    if after(seen, "timeline_edit") && !after(seen, "project_close") {
        return served(moved);
    }
    like_main(method, params)
}

/// Le refus de `project_save` quand le fichier ne s'écrit pas.
fn unwritable() -> Value {
    json!({
        "code": "unwritable",
        "details": null,
        "message": "écrire test.svarog : accès refusé",
    })
}

/// La sauvegarde refusée après une opération qui a écrit.
fn unsaved(method: &str, params: &Value, seen: &[(String, Value)]) -> Reply {
    match params["name"].as_str() {
        Some("timeline_edit") => edited(1),
        Some("project_save") => outcome(&unwritable(), true),
        Some("timeline_inspect") => timeline(method, params, seen),
        _ => like_main(method, params),
    }
}

/// Ce que la vidéo de test rend une fois relue telle que le fichier la
/// porte, et ce que l'écriture laisse à dire.
fn file_read(said: Said) -> Result<Delivery, Box<dyn std::error::Error>> {
    let scene = scene_of(page(|_| {})?)?;
    Ok(Delivery::Wrote {
        said: Some(said),
        scene,
    })
}

/// Les mutations qu'il tue, dans `client/write.rs` : la relecture faite
/// dans la session qui a écrit, qui montre plan3 déplacé que la fermeture
/// perd ; le refus de la sauvegarde rendu sans relecture ; la session
/// neuve ouverte sans fermer la première, ce que le serveur refuse en
/// `already_open`.
#[test]
fn a_refused_save_closes_then_rereads_in_a_fresh_session() -> TestResult {
    let mut bench = Bench::seeing(unsaved)?;
    let refusal = Refusal {
        code: "unwritable".to_owned(),
        message: "écrire test.svarog : accès refusé".to_owned(),
    };
    let delivered = bench.ask(Call::Write(move_plan3()?))?;
    assert_eq!(delivered, file_read(Said::Refused(refusal))?);
    let sessions = [
        "project_open",
        "timeline_inspect",
        "timeline_edit",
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

/// La réponse de l'opération ne se lit pas : elle a peut-être écrit. Rien
/// n'est sauvegardé, et le projet est relu tel que le fichier le porte.
///
/// Les mutations qu'il tue : la réponse illisible prise pour un refus, et
/// relue dans la même session ; prise pour une écriture, et sauvegardée.
#[test]
fn an_edit_whose_answer_does_not_read_rereads_in_a_fresh_session() -> TestResult {
    fn garbled(method: &str, params: &Value, seen: &[(String, Value)]) -> Reply {
        match params["name"].as_str() {
            Some("timeline_edit") => outcome(&json!({ "history_position": "1" }), false),
            Some("timeline_inspect") => timeline(method, params, seen),
            _ => like_main(method, params),
        }
    }
    let mut bench = Bench::seeing(garbled)?;
    let delivered = bench.ask(Call::Write(move_plan3()?))?;
    assert_eq!(delivered, file_read(Said::Unexpected)?);
    let sessions = [
        "project_open",
        "timeline_inspect",
        "timeline_edit",
        "project_close",
        "project_open",
        "timeline_inspect",
        "media_list",
        "project_close",
    ];
    assert_eq!(bench.asked(), sessions);
    Ok(())
}

/// Le refus de `timeline_edit` qui suit l'opération faite, quand le
/// provisoire de la sauvegarde automatique ne se renomme pas.
const UNWRITABLE: (&str, &str) = ("unwritable", "écrire test.autosave.svarog : accès refusé");

/// Le même, quand le projet ne s'écrit pas en JSON pour elle.
const JSON: (&str, &str) = ("json", "projet en JSON : clé non textuelle");

/// Ce que le serveur rend quand l'opération est faite et que sa sauvegarde
/// automatique ne s'écrit pas : le refus `(code, message)` à
/// `timeline_edit`, puis la timeline d'après l'opération tant que la
/// session reste ouverte.
fn autosave_refused(
    (code, message): (&str, &str),
    method: &str,
    params: &Value,
    seen: &[(String, Value)],
) -> Reply {
    let refusal = json!({ "code": code, "details": null, "message": message });
    match params["name"].as_str() {
        Some("timeline_edit") => outcome(&refusal, true),
        Some("timeline_inspect") => timeline(method, params, seen),
        _ => like_main(method, params),
    }
}

fn unwritable_autosave(method: &str, params: &Value, seen: &[(String, Value)]) -> Reply {
    autosave_refused(UNWRITABLE, method, params, seen)
}

fn json_autosave(method: &str, params: &Value, seen: &[(String, Value)]) -> Reply {
    autosave_refused(JSON, method, params, seen)
}

/// `timeline_edit` refuse en `unwritable` ou en `json` une opération qu'il
/// a faite (`ProjectService::command`) : rien n'est sauvegardé, la session
/// se ferme, et le projet est relu tel que le fichier le porte, sous le
/// refus tel que le serveur l'écrit.
///
/// La mutation qu'il tue, dans `client/write.rs` : ce refus pris pour un
/// refus du domaine, qui n'a rien écrit, et relu dans la session qui a
/// écrit, où la vue montre plan3 déplacé, que la fermeture perd.
#[test]
fn an_edit_done_whose_autosave_is_refused_rereads_in_a_fresh_session() -> TestResult {
    let cases: [(Seeing, (&str, &str)); 2] =
        [(unwritable_autosave, UNWRITABLE), (json_autosave, JSON)];
    for (script, (code, message)) in cases {
        let mut bench = Bench::seeing(script)?;
        let refusal = Refusal {
            code: code.to_owned(),
            message: message.to_owned(),
        };
        let delivered = bench.ask(Call::Write(move_plan3()?))?;
        assert_eq!(delivered, file_read(Said::Refused(refusal))?, "{code}");
        let sessions = [
            "project_open",
            "timeline_inspect",
            "timeline_edit",
            "project_close",
            "project_open",
            "timeline_inspect",
            "media_list",
            "project_close",
        ];
        assert_eq!(bench.asked(), sessions, "{code}");
    }
    Ok(())
}

/// La session qui a écrit ne se ferme pas : la fenêtre ne sait plus que
/// le verrou est rendu, rien n'est rouvert, et la scène n'est pas relue.
/// Le refus de la sauvegarde reste dit, puis le refus de la fermeture, qui
/// a empêché la relecture.
///
/// Les mutations qu'il tue : la session neuve ouverte malgré la fermeture
/// refusée ; dans `client/write.rs`, le refus de la sauvegarde perdu sous
/// celui de la fermeture.
#[test]
fn a_close_refused_after_a_refused_save_shows_its_refusal() -> TestResult {
    fn unclosed(method: &str, params: &Value, seen: &[(String, Value)]) -> Reply {
        match params["name"].as_str() {
            Some("project_close") => outcome(&no_project(), true),
            _ => unsaved(method, params, seen),
        }
    }
    let mut bench = Bench::seeing(unclosed)?;
    let unsaved = Refusal {
        code: "unwritable".to_owned(),
        message: "écrire test.svarog : accès refusé".to_owned(),
    };
    let unclosed = Refusal {
        code: "no_project".to_owned(),
        message: "aucun projet ouvert".to_owned(),
    };
    let delivered = bench.ask(Call::Write(move_plan3()?))?;
    let expected = Delivery::Unread {
        said: Some(Said::Refused(unsaved)),
        reread: Said::Refused(unclosed),
    };
    assert_eq!(delivered, expected);
    let session = [
        "project_open",
        "timeline_inspect",
        "timeline_edit",
        "project_save",
        "project_close",
    ];
    assert_eq!(bench.asked(), session);
    Ok(())
}
