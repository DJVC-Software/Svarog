//! La lecture d'un projet d'un seul tenant (`client/read.rs`) : chaque
//! curseur suivi, le verrou rendu quoi qu'il arrive. `invalid_cursor` est
//! dans `restart.rs`, la page trop lourde dans `heavy.rs`, le serveur qui
//! ne répond plus ou n'avance plus dans `stuck.rs`.
//!
//! Les pages servies sont celles que `svarog-mcp` a rendues sur le projet
//! de la vidéo de test, et la scène attendue est assemblée d'une autre
//! réponse du même serveur, sur une seule page (`bench::test_read`) : trois
//! pages mal suivies ne la redonneraient pas.

use serde_json::{Value, json};

use super::bench::{
    Bench, TEST_2, TEST_100, TestResult, like_main, outcome, path, recorded, test_read,
};
use super::stub::Reply;
use crate::domain::{Call, Delivery, Refusal};

/// Le refus de `timeline_inspect` à un curseur d'un autre état, tel que le
/// serveur l'écrit.
pub(super) fn stale() -> Value {
    json!({
        "code": "invalid_cursor",
        "details": { "parameter": "cursor" },
        "message": "curseur inconnu de cet état de la timeline",
    })
}

/// La page de `test-2.json` qui suit `cursor`, ou la première ; un curseur
/// que ces pages n'ont pas écrit est refusé, comme le serveur le refuse.
pub(super) fn test_2(cursor: Option<&str>) -> Reply {
    let Ok(pages) = serde_json::from_str::<Vec<Value>>(TEST_2) else {
        return Reply::Error;
    };
    let at = match cursor {
        None => Some(0),
        Some(cursor) => pages
            .iter()
            .position(|page| page["next_cursor"] == cursor)
            .map(|before| before + 1),
    };
    match at.and_then(|at| pages.get(at)) {
        Some(page) => outcome(page, false),
        None => outcome(&stale(), true),
    }
}

/// Le projet de test en trois pages de deux.
pub(super) fn three_pages(method: &str, params: &Value) -> Reply {
    match params["name"].as_str() {
        Some("timeline_inspect") => test_2(params["arguments"]["cursor"].as_str()),
        _ => like_main(method, params),
    }
}

/// `{ "limit": 100 }`, puis le curseur s'il y en a un.
pub(super) fn inspect(cursor: Option<&str>) -> Value {
    match cursor {
        Some(cursor) => json!({ "limit": 100, "cursor": cursor }),
        None => json!({ "limit": 100 }),
    }
}

pub(super) const SECOND: Option<&str> = Some("b429b009c8395639.2");
pub(super) const THIRD: Option<&str> = Some("b429b009c8395639.4");

/// Les mutations qu'il tue, dans `client/read.rs` : la première page
/// seule, un curseur qui ne part pas (la lecture tourne alors sur la
/// première page jusqu'au délai de l'épreuve), `media_list` sauté, une
/// autre taille de page, le contenu des blocs non demandé (SV-526),
/// `project_close` oublié ou chargé d'arguments.
#[test]
fn a_read_follows_each_cursor_lists_the_media_then_closes() -> TestResult {
    let mut bench = Bench::ready(three_pages)?;
    assert_eq!(bench.ask(Call::Read)?, test_read()?);
    assert_eq!(
        bench.asked(),
        [
            "project_open",
            "timeline_inspect",
            "timeline_inspect",
            "timeline_inspect",
            "media_list",
            "project_close",
        ]
    );
    let path = path()?;
    assert_eq!(
        bench.arguments("project_open"),
        [json!({ "path": path.as_str() })]
    );
    let pages = [inspect(None), inspect(SECOND), inspect(THIRD)];
    assert_eq!(bench.arguments("timeline_inspect"), pages);
    assert_eq!(
        bench.arguments("media_list"),
        [json!({ "limit": 100, "nested_content": true })]
    );
    assert_eq!(bench.arguments("project_close"), [json!({})]);
    assert_eq!(bench.stub.record().most_in_flight, 1);
    Ok(())
}

/// Une fermeture refusée après une lecture entière l'emporte : la
/// fenêtre ne sait plus que le verrou est rendu.
#[test]
fn a_close_refused_after_a_whole_read_shows_its_refusal() -> TestResult {
    fn unclosed(method: &str, params: &Value) -> Reply {
        match params["name"].as_str() {
            Some("project_close") => outcome(&no_project(), true),
            _ => like_main(method, params),
        }
    }
    let mut bench = Bench::ready(unclosed)?;
    let refusal = Refusal {
        code: "no_project".to_owned(),
        message: "aucun projet ouvert".to_owned(),
    };
    assert_eq!(bench.ask(Call::Read)?, Delivery::Refused(refusal));
    Ok(())
}

/// Refusé, `project_open` n'a rien ouvert : rien n'est fermé.
///
/// La mutation qu'il tue : `project_close` envoyé après tout
/// `project_open`, qui fermerait, sur un serveur partagé, le projet
/// qu'un autre y tient.
#[test]
fn a_refused_open_closes_nothing() -> TestResult {
    fn locked(method: &str, params: &Value) -> Reply {
        let refusal = json!({
            "code": "locked",
            "details": { "by_pid": "10964", "since": "1790718498" },
            "message": "projet déjà ouvert par le processus 10964 depuis 1790718498",
        });
        match params["name"].as_str() {
            Some("project_open") => outcome(&refusal, true),
            _ => like_main(method, params),
        }
    }
    let mut bench = Bench::ready(locked)?;
    let refusal = Refusal {
        code: "locked".to_owned(),
        message: "projet déjà ouvert par le processus 10964 depuis 1790718498".to_owned(),
    };
    assert_eq!(bench.ask(Call::Read)?, Delivery::Refused(refusal));
    assert_eq!(bench.asked(), ["project_open"]);
    Ok(())
}

/// Illisible, la réponse de `project_open` ne dit pas si le projet est
/// ouvert : il se ferme comme s'il l'était.
#[test]
fn an_open_whose_answer_does_not_read_is_closed_too() -> TestResult {
    fn nameless(method: &str, params: &Value) -> Reply {
        match params["name"].as_str() {
            Some("project_open") => outcome(&json!({ "name": 3 }), false),
            _ => like_main(method, params),
        }
    }
    let mut bench = Bench::ready(nameless)?;
    assert_eq!(bench.ask(Call::Read)?, Delivery::Unexpected);
    assert_eq!(bench.asked(), ["project_open", "project_close"]);
    Ok(())
}

/// Une nature de fondu que la fenêtre ne connaît pas : la page ne se lit
/// pas, la lecture s'arrête là, et le verrou est rendu.
#[test]
fn a_page_naming_an_unknown_kind_is_unexpected_and_still_closed() -> TestResult {
    fn wipe(method: &str, params: &Value) -> Reply {
        match params["name"].as_str() {
            Some("timeline_inspect") => {
                let Reply::Result(mut result) = recorded(TEST_100) else {
                    return Reply::Error;
                };
                result["structuredContent"]["transitions"][0]["kind"] = json!("wipe");
                Reply::Result(result)
            }
            _ => like_main(method, params),
        }
    }
    let mut bench = Bench::ready(wipe)?;
    assert_eq!(bench.ask(Call::Read)?, Delivery::Unexpected);
    let session = ["project_open", "timeline_inspect", "project_close"];
    assert_eq!(bench.asked(), session);
    Ok(())
}

/// `no_project`, tel que le serveur l'écrit.
pub(super) fn no_project() -> Value {
    json!({ "code": "no_project", "details": null, "message": "aucun projet ouvert" })
}
