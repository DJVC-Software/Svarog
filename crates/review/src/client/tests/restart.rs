//! `invalid_cursor` pendant une lecture (`client/read.rs`) : la lecture
//! repart de la première page, timeline et catalogue, deux fois au plus.
//!
//! Le bouchon y change d'état pour de bon, comme un serveur sous une
//! écriture : l'état A est le projet de test en trois pages de deux, son
//! catalogue en deux pages ; l'état B, le même projet en une page, la voix
//! posée une seconde plus tard, et un catalogue qui nomme autrement chaque
//! média. Le curseur refusé est celui de l'état A, que l'état B ne
//! reconnaît plus. Une lecture qui garderait la moindre page de A rendrait
//! une scène que B seul ne donne pas.

use std::error::Error as StdError;
use std::sync::atomic::{AtomicBool, Ordering};

use serde_json::{Value, json};

use super::bench::{Bench, TEST_100, TEST_MEDIA, TestResult, like_main, outcome};
use super::reading::{SECOND, THIRD, inspect, stale, test_2, three_pages};
use super::stub::Reply;
use crate::domain::{Call, Delivery, Refusal, Scene};

/// Le catalogue de l'état A en deux pages de deux médias ; la seconde
/// suit le curseur `"1"`, que l'état A seul a écrit.
fn catalog_a(cursor: Option<&str>) -> Reply {
    let Ok(catalog) = serde_json::from_str::<Value>(TEST_MEDIA) else {
        return Reply::Error;
    };
    let Some(media) = catalog["media"].as_array() else {
        return Reply::Error;
    };
    let (first, second) = media.split_at(2);
    match cursor {
        None => outcome(&json!({ "media": first, "next_cursor": "1" }), false),
        Some("1") => outcome(&json!({ "media": second, "next_cursor": null }), false),
        Some(_) => outcome(&stale(), true),
    }
}

/// La timeline de l'état B : celle du projet de test, la voix déplacée de
/// 1 s à 2 s.
fn timeline_b() -> Result<Value, Box<dyn StdError>> {
    let mut page: Value = serde_json::from_str(TEST_100)?;
    let voice = &mut page["clips"][3];
    if voice["media_id"] != "3" {
        return Err(format!("la voix n'est pas le quatrième clip : {voice}").into());
    }
    voice["position"] = Value::from("2/1");
    voice["end"] = Value::from("12/1");
    page["duration"] = Value::from("12/1");
    Ok(page)
}

/// Le catalogue de l'état B : les mêmes médias, chacun sous un autre nom.
fn catalog_b() -> Result<Value, Box<dyn StdError>> {
    let mut catalog: Value = serde_json::from_str(TEST_MEDIA)?;
    let media = catalog["media"]
        .as_array_mut()
        .ok_or("catalogue sans médias")?;
    for medium in media {
        let name = medium["file_name"].as_str().ok_or("média sans nom")?;
        medium["file_name"] = Value::from(format!("b-{name}"));
    }
    Ok(catalog)
}

/// L'état B, où aucune page n'a de suite : tout curseur est refusé.
fn state_b(params: &Value) -> Reply {
    if params["arguments"]["cursor"].is_string() {
        return outcome(&stale(), true);
    }
    match params["name"].as_str() {
        Some("timeline_inspect") => timeline_b().map_or(Reply::Error, |page| outcome(&page, false)),
        Some("media_list") => catalog_b().map_or(Reply::Error, |catalog| outcome(&catalog, false)),
        _ => Reply::Error,
    }
}

/// L'état A, ou l'état B une fois `changed` levé.
fn either(method: &str, params: &Value, changed: &AtomicBool) -> Reply {
    let tool = params["name"].as_str();
    if !matches!(tool, Some("timeline_inspect" | "media_list")) {
        return like_main(method, params);
    }
    if changed.load(Ordering::SeqCst) {
        return state_b(params);
    }
    let cursor = params["arguments"]["cursor"].as_str();
    match tool {
        Some("media_list") => catalog_a(cursor),
        _ => test_2(cursor),
    }
}

/// Ce que la fenêtre doit montrer : l'état B, assemblé sans le client.
fn read_b() -> Result<Delivery, Box<dyn StdError>> {
    let page = serde_json::from_value(timeline_b()?)?;
    let media = serde_json::from_value(catalog_b()?)?;
    Ok(Delivery::Read {
        name: None,
        scene: Scene::assemble(vec![page], vec![media])?,
    })
}

/// L'état change entre la première et la deuxième page de la timeline : la
/// lecture reprend à la première page de l'état nouveau, et rend la scène
/// de celui-ci seul.
///
/// Les mutations qu'elle tue, dans `client/read.rs` : aucune reprise, et le
/// premier `invalid_cursor` se montre ; une reprise qui rejoue le curseur
/// refusé ; une reprise qui garde la première page de l'état ancien.
#[test]
fn a_timeline_that_changes_between_two_pages_is_read_again_from_its_first() -> TestResult {
    fn changing(method: &str, params: &Value) -> Reply {
        // Seule cette épreuve lit ce drapeau.
        static CHANGED: AtomicBool = AtomicBool::new(false);
        let paging = params["arguments"]["cursor"] == SECOND.unwrap_or_default();
        if params["name"] == "timeline_inspect" && paging && !CHANGED.swap(true, Ordering::SeqCst) {
            return outcome(&stale(), true);
        }
        either(method, params, &CHANGED)
    }
    let mut bench = Bench::ready(changing)?;
    assert_eq!(bench.ask(Call::Read)?, read_b()?);
    let pages = [inspect(None), inspect(SECOND), inspect(None)];
    assert_eq!(bench.arguments("timeline_inspect"), pages);
    assert_eq!(
        bench.arguments("media_list"),
        [json!({ "limit": 100, "nested_content": true })]
    );
    Ok(())
}

/// L'état change entre les deux pages du catalogue : la lecture reprend à
/// la première page de la timeline, puis relit le catalogue de l'état
/// nouveau. `media_list` refuse un curseur périmé du même `invalid_cursor`
/// que `timeline_inspect` (`tools/media.rs` du serveur).
///
/// Les mutations qu'elle tue, dans `client/read.rs` : le refus du
/// catalogue pris pour une panne ; une reprise qui ne relit que le
/// catalogue, et garde la timeline de l'état ancien ; une reprise qui
/// garde la première page du catalogue ancien, qui nomme `plan1.mp4` ce
/// que l'état nouveau nomme `b-plan1.mp4`.
#[test]
fn a_catalog_that_changes_between_two_pages_is_read_again_with_its_timeline() -> TestResult {
    fn changing(method: &str, params: &Value) -> Reply {
        // Seule cette épreuve lit ce drapeau.
        static CHANGED: AtomicBool = AtomicBool::new(false);
        let paging = params["arguments"]["cursor"] == "1";
        if params["name"] == "media_list" && paging && !CHANGED.swap(true, Ordering::SeqCst) {
            return outcome(&stale(), true);
        }
        either(method, params, &CHANGED)
    }
    let mut bench = Bench::ready(changing)?;
    assert_eq!(bench.ask(Call::Read)?, read_b()?);
    let pages = [
        inspect(None),
        inspect(SECOND),
        inspect(THIRD),
        inspect(None),
    ];
    assert_eq!(bench.arguments("timeline_inspect"), pages);
    let catalog = [
        json!({ "limit": 100, "nested_content": true }),
        json!({ "limit": 100, "nested_content": true, "cursor": "1" }),
        json!({ "limit": 100, "nested_content": true }),
    ];
    assert_eq!(bench.arguments("media_list"), catalog);
    Ok(())
}

/// Un état qui change sous chaque lecture : trois lectures de deux pages,
/// exactement six `timeline_inspect`, puis le refus tel qu'il est écrit,
/// et le verrou rendu.
///
/// Les mutations qu'il tue : `invalid_cursor` pris pour une panne (deux
/// pages), une autre borne de reprises (quatre, ou huit pages), une
/// reprise qui rejoue le curseur refusé au lieu de repartir sans lui, et
/// le verrou gardé après le dernier refus.
#[test]
fn a_cursor_refused_on_every_second_page_costs_six_pages_then_shows_the_refusal() -> TestResult {
    fn always_stale(method: &str, params: &Value) -> Reply {
        let paging = params["arguments"]["cursor"].is_string();
        if params["name"] == "timeline_inspect" && paging {
            return outcome(&stale(), true);
        }
        three_pages(method, params)
    }
    let mut bench = Bench::ready(always_stale)?;
    let refusal = Refusal {
        code: "invalid_cursor".to_owned(),
        message: "curseur inconnu de cet état de la timeline".to_owned(),
    };
    assert_eq!(bench.ask(Call::Read)?, Delivery::Refused(refusal));
    let (first, second) = (inspect(None), inspect(SECOND));
    let six = [
        first.clone(),
        second.clone(),
        first.clone(),
        second.clone(),
        first,
        second,
    ];
    assert_eq!(bench.arguments("timeline_inspect"), six);
    let session: Vec<&str> = ["project_open"]
        .into_iter()
        .chain(["timeline_inspect"; 6])
        .chain(["project_close"])
        .collect();
    assert_eq!(bench.asked(), session);
    Ok(())
}
