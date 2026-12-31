//! Le projet gardé ouvert (`client/held.rs`) : ouvert une fois, jamais
//! refermé, et sauvegardé après chaque écriture.

use serde_json::{Value, json};

use super::bench::{Bench, TestResult, like_main, outcome};
use super::reading::no_project;
use super::stub::{Answers, Reply};
use super::writing::after;
use crate::domain::{Call, Delivery, Edit, Said};

/// Un serveur qui ne tient aucun projet avant `project_open`, et dont
/// l'historique répond.
fn serves(method: &str, params: &Value, seen: &[(String, Value)]) -> Reply {
    match (method, params["name"].as_str()) {
        ("resources/read", _) if !after(seen, "project_open") => Reply::Rejected(json!({
            "code": -32002,
            "message": "aucun projet ouvert",
            "data": no_project(),
        })),
        (_, Some("timeline_undo")) => outcome(&json!({ "history_position": 0 }), false),
        (_, Some("project_save")) => outcome(&json!({}), false),
        _ => like_main(method, params),
    }
}

/// Le même, dont la sauvegarde est refusée.
fn unsaved(method: &str, params: &Value, seen: &[(String, Value)]) -> Reply {
    match params["name"].as_str() {
        Some("project_save") => outcome(&json!({ "code": "unwritable", "message": "non" }), true),
        _ => serves(method, params, seen),
    }
}

/// L'annulation défait une opération de la session : elle n'a de sens que
/// si le projet n'a pas été refermé depuis.
///
/// La mutation qu'il tue : le projet rouvert à chaque échange, dont
/// l'historique naîtrait vide.
#[test]
fn the_project_is_opened_once_and_saved_after_each_write() -> TestResult {
    let mut bench = Bench::held(Answers::Seeing(serves))?;
    assert!(matches!(bench.ask(Call::Read)?, Delivery::Read { .. }));
    assert!(matches!(bench.ask(Call::Reread)?, Delivery::Read { .. }));
    let wrote = bench.ask(Call::Write(Edit::undo()))?;
    assert!(
        matches!(wrote, Delivery::Wrote { said: None, .. }),
        "{wrote:?}"
    );
    let tools = ["project_open", "timeline_undo", "project_save"];
    let asked = bench.asked();
    let called: Vec<_> = asked
        .iter()
        .filter(|asked| tools.contains(&asked.as_str()) || *asked == "project_close")
        .collect();
    assert_eq!(called, tools);
    Ok(())
}

/// La mutation qu'il tue : une sauvegarde refusée passée sous silence.
#[test]
fn a_refused_save_is_said_beside_the_write() -> TestResult {
    let mut bench = Bench::held(Answers::Seeing(unsaved))?;
    bench.ask(Call::Read)?;
    let wrote = bench.ask(Call::Write(Edit::undo()))?;
    let Delivery::Wrote {
        said: Some(Said::Refused(refusal)),
        ..
    } = wrote
    else {
        return Err(format!("{wrote:?}").into());
    };
    assert_eq!(refusal.code, "unwritable");
    Ok(())
}
