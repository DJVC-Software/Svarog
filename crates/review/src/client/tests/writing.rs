//! L'écriture d'un geste d'un seul tenant (`client/write.rs`) : l'ordre
//! exact de ses requêtes, et ce qu'elle rend quand l'ouverture ou
//! l'opération est refusée, ou n'écrit rien. La garde est dans
//! `guarding.rs`, la session neuve dans `fresh.rs`.
//!
//! Un serveur qui meurt au milieu d'une écriture n'est pas éprouvé ici :
//! la tâche de l'attache le voit partir et rend `Lost` d'elle-même
//! (`client.rs`), avant que l'écriture ne rende quoi que ce soit, si bien
//! qu'aucune épreuve ne tomberait sur ce que l'écriture en fait.
//!
//! Le projet est celui de la vidéo de test (`bench::TEST_100`) : sur V1,
//! la piste 4, plan3 est le clip 8 en [6, 9) ; sur Voix, la piste 5, la
//! voix est le clip 9 en [1, 11). Le geste déplace plan3 en 151/24 sur
//! sa piste. Chaque attendu est un littéral.

use std::error::Error as StdError;

use serde_json::{Value, json};
use svarog_timeline::{TimeRange, Timecode};

use super::bench::{Bench, TEST_100, TEST_MEDIA, TestResult, like_main, outcome, path};
use super::reading::inspect;
use super::stub::Reply;
use crate::domain::{Call, Delivery, Edit, ItemId, Op, Placed, Refusal, Said, Scene, TrackId};

/// Le clip `id` sur la piste `on`, en `[start, start + duration)`, en
/// secondes entières.
pub(super) fn placed(
    on: &str,
    id: &str,
    start: i64,
    duration: i64,
) -> Result<Placed, Box<dyn StdError>> {
    Ok(Placed {
        track: TrackId(on.to_owned()),
        clip: ItemId(id.to_owned()),
        span: TimeRange::new(Timecode::new(start, 1)?, Timecode::new(duration, 1)?)?,
    })
}

/// Plan3 déplacé en 151/24 sur V1, gardé tel que la scène le place.
pub(super) fn move_plan3() -> Result<Edit, Box<dyn StdError>> {
    Ok(Edit {
        op: Op::Move {
            clip: ItemId("8".to_owned()),
            track: TrackId("4".to_owned()),
            at: Timecode::new(151, 24)?,
        },
        guard: vec![placed("4", "8", 6, 3)?],
    })
}

/// `timeline_inspect` de la garde de plan3 : V1 sur [6, 9).
pub(super) fn guard_plan3() -> Value {
    json!({ "track_id": "4", "range": { "start": "6/1", "duration": "3/1" }, "limit": 100 })
}

/// Le `move` de plan3, tel que le serveur le lit.
pub(super) fn move_wire() -> Value {
    json!({ "op": "move", "clip_id": "8", "track_id": "4", "at": "151/24" })
}

/// La réponse de `timeline_edit` à l'historique de rang `position`.
pub(crate) fn edited(position: u64) -> Reply {
    let report = json!({
        "created_clip_ids": [],
        "created_track_ids": [],
        "duration": "11/1",
        "duration_display": "00:00:11.000",
        "history_position": position,
    });
    outcome(&report, false)
}

/// La page du projet de test retouchée par `edit`.
pub(super) fn page(edit: impl FnOnce(&mut Value)) -> Result<Value, Box<dyn StdError>> {
    let mut page: Value = serde_json::from_str(TEST_100)?;
    edit(&mut page);
    Ok(page)
}

/// Plan3 en 151/24, le fondu de sa coupe d'entrée retiré : ce que le
/// serveur relit après le `move`.
pub(super) fn moved(page: &mut Value) {
    page["clips"][2]["position"] = json!("151/24");
    if let Some(fades) = page["transitions"].as_array_mut() {
        fades.retain(|fade| fade["at"] != "6/1");
    }
}

/// La scène d'une page, assemblée sans le client.
pub(super) fn scene_of(page: Value) -> Result<Scene, Box<dyn StdError>> {
    let media = serde_json::from_str(TEST_MEDIA)?;
    Ok(Scene::assemble(
        vec![serde_json::from_value(page)?],
        vec![media],
    )?)
}

/// La page servie : `page` retouchée par `edit`, ou une erreur de
/// protocole si elle ne se fait pas.
pub(crate) fn served(edit: impl FnOnce(&mut Value)) -> Reply {
    page(edit).map_or(Reply::Error, |page| outcome(&page, false))
}

/// Vrai si `seen` porte déjà une requête de l'outil `tool`.
pub(crate) fn after(seen: &[(String, Value)], tool: &str) -> bool {
    seen.iter().any(|(_, params)| params["name"] == tool)
}

/// Ce que la vidéo de test rend, `timeline_edit` et `project_save`
/// aboutis : la timeline relue après l'opération porte plan3 déplacé.
fn writes(method: &str, params: &Value, seen: &[(String, Value)]) -> Reply {
    match params["name"].as_str() {
        Some("timeline_edit") => edited(1),
        Some("project_save") => outcome(&json!({}), false),
        Some("timeline_inspect") if after(seen, "timeline_edit") => served(moved),
        _ => like_main(method, params),
    }
}

/// Les mutations qu'il tue, dans `client/write.rs` : la sauvegarde
/// oubliée ; la garde sautée ; la relecture faite dans une session
/// rouverte ; dans `client/write/request.rs`, un temps écrit par son
/// affichage, ou la garde relue sans `track_id`.
#[test]
fn a_write_opens_guards_edits_saves_rereads_then_closes() -> TestResult {
    let mut bench = Bench::seeing(writes)?;
    let delivered = bench.ask(Call::Write(move_plan3()?))?;
    let expected = Delivery::Wrote {
        said: None,
        scene: scene_of(page(moved)?)?,
    };
    assert_eq!(delivered, expected);
    let session = [
        "project_open",
        "timeline_inspect",
        "timeline_edit",
        "project_save",
        "timeline_inspect",
        "media_list",
        "project_close",
    ];
    assert_eq!(bench.asked(), session);
    let path = path()?;
    assert_eq!(
        bench.arguments("project_open"),
        [json!({ "path": path.as_str() })]
    );
    assert_eq!(
        bench.arguments("timeline_inspect"),
        [guard_plan3(), inspect(None)]
    );
    assert_eq!(bench.arguments("timeline_edit"), [move_wire()]);
    assert_eq!(bench.arguments("project_save"), [json!({})]);
    assert_eq!(bench.arguments("project_close"), [json!({})]);
    assert_eq!(bench.stub.record().most_in_flight, 1);
    Ok(())
}

/// Le domaine refuse : rien n'est sauvegardé, la scène est relue, et le
/// refus est rendu tel qu'il est écrit.
///
/// Les mutations qu'elle tue, dans `client/write.rs` : la sauvegarde
/// envoyée après un refus ; le refus pris pour une session qui ne dit plus
/// ce que le fichier porte, fermée puis relue dans une session neuve.
#[test]
fn a_refused_edit_saves_nothing_rereads_and_closes() -> TestResult {
    fn blocked(method: &str, params: &Value) -> Reply {
        let refusal = json!({
            "code": "command",
            "details": null,
            "message": "commande refusée : clip ClipId(8) : le voisin ClipId(9) bloque",
        });
        match params["name"].as_str() {
            Some("timeline_edit") => outcome(&refusal, true),
            _ => like_main(method, params),
        }
    }
    let mut bench = Bench::ready(blocked)?;
    let refusal = Refusal {
        code: "command".to_owned(),
        message: "commande refusée : clip ClipId(8) : le voisin ClipId(9) bloque".to_owned(),
    };
    let scene = scene_of(page(|_| {})?)?;
    let expected = Delivery::Wrote {
        said: Some(Said::Refused(refusal)),
        scene,
    };
    assert_eq!(bench.ask(Call::Write(move_plan3()?))?, expected);
    let session = [
        "project_open",
        "timeline_inspect",
        "timeline_edit",
        "timeline_inspect",
        "media_list",
        "project_close",
    ];
    assert_eq!(bench.asked(), session);
    Ok(())
}

/// L'agent tient le projet : l'ouverture est refusée, rien n'est écrit,
/// relu ni fermé.
///
/// Les mutations qu'il tue : `project_close` envoyé après un
/// `project_open` refusé, qui fermerait, sur un serveur partagé, le projet
/// qu'un autre y tient ; le refus ignoré, et la garde et l'opération
/// envoyées quand même.
#[test]
fn a_refused_open_writes_nothing_and_closes_nothing() -> TestResult {
    fn locked(method: &str, params: &Value) -> Reply {
        let refusal = json!({
            "code": "locked",
            "details": { "by_pid": "24988", "since": "1791016545" },
            "message": "projet déjà ouvert par le processus 24988 depuis 1791016545",
        });
        match params["name"].as_str() {
            Some("project_open") => outcome(&refusal, true),
            _ => like_main(method, params),
        }
    }
    let mut bench = Bench::ready(locked)?;
    let refusal = Refusal {
        code: "locked".to_owned(),
        message: "projet déjà ouvert par le processus 24988 depuis 1791016545".to_owned(),
    };
    let delivered = bench.ask(Call::Write(move_plan3()?))?;
    assert_eq!(delivered, Delivery::Refused(refusal));
    assert_eq!(bench.asked(), ["project_open"]);
    Ok(())
}

/// Illisible, la réponse de `project_open` ne dit pas si le projet est
/// ouvert : il se ferme, et rien n'est écrit.
///
/// La mutation qu'il tue : l'ouverture illisible rendue sans fermer, le
/// verrou peut-être gardé.
#[test]
fn an_open_whose_answer_does_not_read_writes_nothing_and_is_closed() -> TestResult {
    fn nameless(method: &str, params: &Value) -> Reply {
        match params["name"].as_str() {
            Some("project_open") => Reply::Result(json!({ "isError": false })),
            _ => like_main(method, params),
        }
    }
    let mut bench = Bench::ready(nameless)?;
    let delivered = bench.ask(Call::Write(move_plan3()?))?;
    assert_eq!(delivered, Delivery::Unexpected);
    assert_eq!(bench.asked(), ["project_open", "project_close"]);
    Ok(())
}

/// Un rang d'historique nul : l'opération n'a rien écrit, et le fichier
/// n'est pas réécrit.
///
/// La mutation qu'il tue : la sauvegarde envoyée quel que soit le rang.
#[test]
fn an_edit_that_writes_nothing_is_not_saved() -> TestResult {
    fn idle(method: &str, params: &Value) -> Reply {
        match params["name"].as_str() {
            Some("timeline_edit") => edited(0),
            _ => like_main(method, params),
        }
    }
    let mut bench = Bench::ready(idle)?;
    let scene = scene_of(page(|_| {})?)?;
    let expected = Delivery::Wrote { said: None, scene };
    assert_eq!(bench.ask(Call::Write(move_plan3()?))?, expected);
    let session = [
        "project_open",
        "timeline_inspect",
        "timeline_edit",
        "timeline_inspect",
        "media_list",
        "project_close",
    ];
    assert_eq!(bench.asked(), session);
    Ok(())
}
