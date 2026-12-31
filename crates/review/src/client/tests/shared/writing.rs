//! L'écriture sur le serveur partagé (`client/shared.rs`) : la garde, un
//! seul `timeline_edit`, puis la relecture entière, la ressource du projet,
//! dans la session que l'agent écrit aussi ; ni ouverture, ni sauvegarde,
//! ni fermeture, et aucune session neuve sur un refus qui suit l'opération
//! faite.
//!
//! Le bouchon y joue le processus qui tient le projet de test : la
//! ressource qu'il rend après `timeline_edit` porte l'opération, même sous
//! un refus en `unwritable`, qui suit l'opération faite
//! (`ProjectService::command`), et sous une réponse qui ne se lit pas,
//! l'opération ayant pu se faire. Le geste est celui des épreuves de
//! l'attache enfant : plan3 déplacé en 151/24 sur V1
//! (`client/tests/writing.rs`). La scène attendue est assemblée de la page
//! que cette opération laisse, sans le décodeur de la ressource.

use serde_json::{Value, json};

use super::{moved_state, no_project_refusal, shared_scene, unopened};
use crate::client::tests::bench::{Bench, TestResult, current, like_main, outcome, path};
use crate::client::tests::stub::{Answers, Reply};
use crate::client::tests::writing::{
    after, edited, guard_plan3, move_plan3, move_wire, moved, page, served,
};
use crate::domain::{Call, Delivery, Refusal, Said};

/// Le processus tient le projet de test ; `edit` répond à
/// `timeline_edit`, et la ressource relue ensuite porte plan3 déplacé.
fn holding(edit: Reply, method: &str, params: &Value, seen: &[(String, Value)]) -> Reply {
    match (method, params["name"].as_str()) {
        (_, Some("timeline_edit")) => edit,
        (_, Some("project_save")) => outcome(&json!({}), false),
        ("resources/read", _) if after(seen, "timeline_edit") => current(moved_state),
        _ => like_main(method, params),
    }
}

/// Ce que la fenêtre doit voir : plan3 relu en 151/24, sous `said`.
fn moved_under(said: Option<Said>) -> Result<Delivery, Box<dyn std::error::Error>> {
    Ok(Delivery::Wrote {
        said,
        scene: shared_scene(page(moved)?)?,
    })
}

/// La suite d'une écriture partagée dont la garde tient.
const GUARDED: [&str; 3] = ["timeline_inspect", "timeline_edit", "resources/read"];

/// Les mutations qu'il tue, dans `client/tenure.rs` et `client/shared.rs` :
/// l'écriture partagée menée comme celle de l'attache enfant ; la
/// sauvegarde envoyée après l'opération ; la garde sautée ; la relecture
/// sautée ; la relecture faite de pages.
#[test]
fn a_shared_write_guards_edits_and_rereads_without_opening_saving_or_closing() -> TestResult {
    fn accepted(method: &str, params: &Value, seen: &[(String, Value)]) -> Reply {
        holding(edited(1), method, params, seen)
    }
    let mut bench = Bench::shared(Answers::Seeing(accepted), Some(path()?))?;
    let delivered = bench.ask(Call::Write(move_plan3()?))?;
    assert_eq!(delivered, moved_under(None)?);
    assert_eq!(bench.asked(), GUARDED);
    assert_eq!(bench.arguments("timeline_inspect"), [guard_plan3()]);
    assert_eq!(bench.arguments("timeline_edit"), [move_wire()]);
    assert_eq!(bench.stub.record().most_in_flight, 1);
    Ok(())
}

/// Le processus ne tient plus de projet : la garde est refusée, la
/// relecture aussi, et le projet donné à l'attache n'est pas ouvert. Le
/// refus se dit une fois, celui qui a empêché la relecture.
///
/// La mutation qu'il tue : la relecture de l'écriture menée comme une
/// lecture, qui ouvre le projet donné sur `no_project`.
#[test]
fn a_write_with_no_project_open_opens_nothing() -> TestResult {
    let mut bench = Bench::shared(Answers::Each(unopened), Some(path()?))?;
    let delivered = bench.ask(Call::Write(move_plan3()?))?;
    let expected = Delivery::Unread {
        said: None,
        reread: Said::Refused(no_project_refusal()),
    };
    assert_eq!(delivered, expected);
    assert_eq!(bench.asked(), ["timeline_inspect", "resources/read"]);
    Ok(())
}

/// L'opération aboutit, puis l'agent ferme le projet avant la relecture :
/// rien ne dit le geste refusé ; la fenêtre dit qu'elle n'a pas relu, et
/// pourquoi, tel que le serveur l'écrit.
///
/// La mutation qu'il tue, dans `client/write.rs` : le refus de la
/// relecture rendu seul, comme une écriture refusée, et la fenêtre montre
/// le clip revenu à sa place d'avant sous ce refus.
#[test]
fn an_edit_done_then_unread_is_not_shown_refused() -> TestResult {
    fn closed_after(method: &str, params: &Value, seen: &[(String, Value)]) -> Reply {
        match method {
            "resources/read" if after(seen, "timeline_edit") => unopened(method, params),
            _ => holding(edited(1), method, params, seen),
        }
    }
    let mut bench = Bench::shared(Answers::Seeing(closed_after), Some(path()?))?;
    let delivered = bench.ask(Call::Write(move_plan3()?))?;
    let expected = Delivery::Unread {
        said: None,
        reread: Said::Refused(no_project_refusal()),
    };
    assert_eq!(delivered, expected);
    let asked = ["timeline_inspect", "timeline_edit", "resources/read"];
    assert_eq!(bench.asked(), asked);
    Ok(())
}

/// `timeline_edit` refuse en `unwritable` une opération qu'il a faite :
/// la session partagée la porte, la relecture la montre, et le refus est
/// dit au-dessus, sans session neuve.
///
/// La mutation qu'il tue : ce refus traité comme en attache enfant, la
/// session fermée sans sauvegarde puis le projet rouvert.
#[test]
fn an_edit_whose_autosave_is_refused_is_reread_in_the_shared_session() -> TestResult {
    fn unwritable(method: &str, params: &Value, seen: &[(String, Value)]) -> Reply {
        let refusal = json!({
            "code": "unwritable",
            "details": null,
            "message": "écrire test.autosave.svarog : accès refusé",
        });
        holding(outcome(&refusal, true), method, params, seen)
    }
    let mut bench = Bench::shared(Answers::Seeing(unwritable), Some(path()?))?;
    let refusal = Refusal {
        code: "unwritable".to_owned(),
        message: "écrire test.autosave.svarog : accès refusé".to_owned(),
    };
    let delivered = bench.ask(Call::Write(move_plan3()?))?;
    assert_eq!(delivered, moved_under(Some(Said::Refused(refusal)))?);
    assert_eq!(bench.asked(), GUARDED);
    Ok(())
}

/// Illisible, la réponse de `timeline_edit` ne dit pas si l'opération est
/// faite : la relecture, dans la session partagée, le dit.
///
/// La mutation qu'il tue : la réponse illisible traitée comme en attache
/// enfant, la session fermée puis le projet rouvert.
#[test]
fn an_edit_whose_answer_does_not_read_is_reread_in_the_shared_session() -> TestResult {
    fn garbled(method: &str, params: &Value, seen: &[(String, Value)]) -> Reply {
        holding(
            Reply::Result(json!({ "isError": false })),
            method,
            params,
            seen,
        )
    }
    let mut bench = Bench::shared(Answers::Seeing(garbled), Some(path()?))?;
    let delivered = bench.ask(Call::Write(move_plan3()?))?;
    assert_eq!(delivered, moved_under(Some(Said::Unexpected))?);
    assert_eq!(bench.asked(), GUARDED);
    Ok(())
}

/// L'agent a déplacé plan3 depuis la lecture de la fenêtre : la garde le
/// voit, rien n'est écrit, et la scène est relue.
///
/// La mutation qu'elle tue : le désaccord de la garde ignoré sur le
/// serveur partagé, et le `move` part.
#[test]
fn a_guard_that_disagrees_writes_nothing_and_rereads() -> TestResult {
    fn shifted(page: &mut Value) {
        page["clips"][2]["position"] = json!("7/1");
    }
    fn moved_by_the_agent(method: &str, params: &Value) -> Reply {
        match (method, params["name"].as_str()) {
            (_, Some("timeline_inspect")) => served(shifted),
            ("resources/read", _) => current(|state| {
                state["timeline"]["tracks"][0]["clips"][2]["position"] = json!("7/1");
            }),
            _ => like_main(method, params),
        }
    }
    let mut bench = Bench::shared(Answers::Each(moved_by_the_agent), None)?;
    let expected = Delivery::Wrote {
        said: Some(Said::Stale),
        scene: shared_scene(page(shifted)?)?,
    };
    assert_eq!(bench.ask(Call::Write(move_plan3()?))?, expected);
    assert_eq!(bench.asked(), ["timeline_inspect", "resources/read"]);
    Ok(())
}
