//! Le rang d'historique pendant une lecture (`client/read.rs`, SV-269) :
//! une page qui ne porte pas le rang de la première a été lue sur un autre
//! état, et la lecture reprend depuis la première page, deux fois au plus,
//! comme sur `invalid_cursor`.
//!
//! Le bouchon y joue le serveur de l'attache enfant, la seule qui lise
//! encore par pages, l'attache partagée lisant la ressource du projet
//! d'un tenant (SV-276, `client/current.rs`). Il y écrit entre deux pages
//! sans que le curseur ne s'en aperçoive — une borne de sortie rognée
//! sans ripple, par exemple —, ce qu'aucun client ne fait au serveur que
//! la fenêtre lance, elle seule y étant cliente : la règle est celle de la
//! lecture par pages, pas d'une attache. Les pages restent celles du
//! projet de test en trois pages de deux (`test-2.json`), seul leur rang
//! bouge. Chaque épreuve compte ses `timeline_inspect` dans son propre
//! compteur.

use std::sync::atomic::{AtomicUsize, Ordering};

use serde_json::{Value, json};

use super::bench::{Bench, TestResult, like_main, outcome, test_read};
use super::reading::{SECOND, THIRD, inspect, test_2};
use super::stub::Reply;
use crate::domain::{Call, Delivery};

/// La page de `test-2.json` que `params` demande, son résumé portant
/// `rank` en plus.
fn ranked(params: &Value, rank: &Value) -> Reply {
    let Reply::Result(mut result) = test_2(params["arguments"]["cursor"].as_str()) else {
        return Reply::Error;
    };
    let (Some(page), Some(fields)) = (
        result["structuredContent"].as_object_mut(),
        rank.as_object(),
    ) else {
        return Reply::Error;
    };
    page.extend(fields.clone());
    outcome(&Value::Object(page.clone()), false)
}

/// Le projet de test, chaque page de timeline portant le rang que `rank`
/// donne au rang de l'appel, depuis zéro.
pub(crate) fn serving(
    method: &str,
    params: &Value,
    calls: &AtomicUsize,
    rank: fn(usize) -> Value,
) -> Reply {
    match params["name"].as_str() {
        Some("timeline_inspect") => ranked(params, &rank(calls.fetch_add(1, Ordering::SeqCst))),
        _ => like_main(method, params),
    }
}

/// L'agent écrit une fois, entre la première et la deuxième page : la
/// lecture reprend à la première page, et rend la scène que trois pages
/// d'un même rang donnent.
///
/// La mutation qu'elle tue, dans `client/read.rs` : le rang jamais
/// comparé, et la lecture mêlée rendue comme l'état du serveur.
#[test]
fn a_rank_that_moves_between_two_pages_restarts_the_read_from_its_first() -> TestResult {
    fn once(method: &str, params: &Value) -> Reply {
        static CALLS: AtomicUsize = AtomicUsize::new(0);
        let rank = |call| json!({ "history_position": if call == 0 { 4 } else { 5 } });
        serving(method, params, &CALLS, rank)
    }
    let mut bench = Bench::ready(once)?;
    assert_eq!(bench.ask(Call::Read)?, test_read()?);
    let pages = [
        inspect(None),
        inspect(SECOND),
        inspect(None),
        inspect(SECOND),
        inspect(THIRD),
    ];
    assert_eq!(bench.arguments("timeline_inspect"), pages);
    Ok(())
}

/// Au palier de la profondeur, le rang reste en place et seul le nom de
/// la prochaine annulation change : c'est assez pour reprendre.
///
/// La mutation qu'elle tue, dans `domain/scene/page/rank.rs` : les seuls
/// rangs comparés, sans les noms.
#[test]
fn at_the_depth_a_name_that_changes_alone_restarts_the_read() -> TestResult {
    fn renamed(method: &str, params: &Value) -> Reply {
        static CALLS: AtomicUsize = AtomicUsize::new(0);
        let rank = |call| {
            let undo = if call == 0 { "trim" } else { "set_transition" };
            json!({ "history_position": 100, "redo_position": 0, "next_undo": undo })
        };
        serving(method, params, &CALLS, rank)
    }
    let mut bench = Bench::ready(renamed)?;
    let (Delivery::Read { scene, .. }, Delivery::Read { scene: test, .. }) =
        (bench.ask(Call::Read)?, test_read()?)
    else {
        return Err("aucune scène".into());
    };
    // La scène gardée est celle de la lecture reprise : son historique
    // nomme la prochaine annulation de la seconde lecture.
    assert_eq!(scene.lanes(), test.lanes());
    assert_eq!(
        scene.facts().history.undo.as_deref(),
        Some("set_transition")
    );
    assert_eq!(bench.arguments("timeline_inspect").len(), 5);
    Ok(())
}

/// L'agent écrit entre chaque page : trois lectures, chacune arrêtée à sa
/// deuxième page, puis le constat, et rien n'est assemblé.
///
/// Les mutations qu'elle tue, dans `client/read.rs` : la reprise sans
/// borne, la lecture tournant jusqu'au délai de l'attache ; une autre
/// borne de reprises ; la dernière lecture mêlée rendue faute de mieux.
#[test]
fn a_rank_that_moves_under_every_read_costs_six_pages_then_says_moved() -> TestResult {
    fn always(method: &str, params: &Value) -> Reply {
        static CALLS: AtomicUsize = AtomicUsize::new(0);
        serving(
            method,
            params,
            &CALLS,
            |call| json!({ "history_position": call }),
        )
    }
    let mut bench = Bench::ready(always)?;
    assert_eq!(bench.ask(Call::Read)?, Delivery::Moved);
    let pages = ["timeline_inspect"; 6];
    let session = [&["project_open"][..], &pages, &["project_close"]].concat();
    assert_eq!(bench.asked(), session);
    Ok(())
}
