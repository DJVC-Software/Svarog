//! Ce que `tools/list` rend au modèle, et comment une réponse d'outil se
//! lit : la forme attendue, un refus tel que le serveur l'écrit, ou rien de
//! lisible. La lecture d'un projet est dans `reading.rs`.

use serde_json::{Value, json};

use super::bench::{Bench, TestResult, like_main, outcome, two_tools};
use super::stub::Reply;
use crate::domain::{Call, Delivery, Refusal};

#[test]
fn tools_list_answered_is_delivered_by_the_names_it_lists() -> TestResult {
    let mut bench = Bench::ready(like_main)?;
    assert_eq!(bench.ask(Call::ListTools)?, two_tools());
    assert_eq!(bench.asked(), ["tools/list"]);
    Ok(())
}

/// Un outil par page, la seconde nommée par le curseur de la première : la
/// mutation qu'il tue, `list_tools(None)` à la place de `list_all_tools`
/// dans `exchange.rs`, que le serveur de `main`, qui rend tout sur une
/// page, laisserait passer.
#[test]
fn every_page_of_tools_list_is_read_before_the_names_are_delivered() -> TestResult {
    fn paged(method: &str, params: &Value) -> Reply {
        let tool = |name| json!({ "name": name, "inputSchema": { "type": "object" } });
        match (method, params["cursor"].as_str()) {
            ("tools/list", None) => Reply::Result(json!({
                "tools": [tool("project_open")],
                "nextCursor": "2",
            })),
            ("tools/list", Some("2")) => {
                Reply::Result(json!({ "tools": [tool("timeline_inspect")] }))
            }
            _ => Reply::Error,
        }
    }
    let mut bench = Bench::ready(paged)?;
    assert_eq!(bench.ask(Call::ListTools)?, two_tools());
    assert_eq!(bench.asked(), ["tools/list", "tools/list"]);
    assert_eq!(bench.stub.record().most_in_flight, 1);
    Ok(())
}

/// Le refus mot pour mot, dans la forme que `svarog-mcp` écrit quand un
/// autre serveur tient le projet ; `details` n'est pas lu.
///
/// Les mutations qu'il tue, dans `client/decode.rs` : un refus lu comme
/// une réponse, ou son message remplacé.
#[test]
fn a_refusal_is_delivered_as_the_server_wrote_it() -> TestResult {
    fn locked(_: &str, _: &Value) -> Reply {
        let refusal = json!({
            "code": "locked",
            "message": "projet déjà ouvert par le processus 10964 depuis 1790718498",
            "details": { "by_pid": "10964", "since": "1790718498" },
        });
        outcome(&refusal, true)
    }
    let mut bench = Bench::ready(locked)?;
    let expected = Delivery::Refused(Refusal {
        code: "locked".to_owned(),
        message: "projet déjà ouvert par le processus 10964 depuis 1790718498".to_owned(),
    });
    assert_eq!(bench.ask(Call::Read)?, expected);
    Ok(())
}

/// La fenêtre ne montre un refus que tel que le serveur l'écrit : sans son
/// message, elle n'en inventerait pas un.
#[test]
fn a_refusal_without_its_message_does_not_read() -> TestResult {
    fn bare(_: &str, _: &Value) -> Reply {
        outcome(&json!({ "code": "locked" }), true)
    }
    let mut bench = Bench::ready(bare)?;
    assert_eq!(bench.ask(Call::Read)?, Delivery::Unexpected);
    Ok(())
}

#[test]
fn a_protocol_error_is_unexpected() -> TestResult {
    let mut bench = Bench::ready(|_, _| Reply::Error)?;
    assert_eq!(bench.ask(Call::ListTools)?, Delivery::Unexpected);
    Ok(())
}
