//! La garde d'une écriture (`client/write.rs`, `domain/edit/guard.rs`) :
//! une lecture par piste des clips que le geste nomme, et rien d'écrit
//! s'ils ont bougé ; puis la forme de chaque opération sur le fil ; enfin
//! la piste d'un rognage relue entière quand son clip a quitté
//! l'intervalle relu.

use std::error::Error as StdError;

use serde_json::{Value, json};
use svarog_timeline::{Edge, TimeRange, Timecode};

use super::bench::{Bench, TestResult, like_main, outcome};
use super::reading::inspect;
use super::stub::Reply;
use super::writing::{edited, guard_plan3, move_plan3, move_wire, page, placed, scene_of, served};
use crate::domain::{Call, Delivery, Edit, ItemId, Op, Said, Seen, Times, TrackId};

/// L'opération et la sauvegarde aboutissent ; chaque lecture rend le
/// projet de test.
fn accepting(method: &str, params: &Value) -> Reply {
    match params["name"].as_str() {
        Some("timeline_edit") => edited(1),
        Some("project_save") => outcome(&json!({}), false),
        _ => like_main(method, params),
    }
}

/// Plan3 posé en 7 s depuis la lecture de la fenêtre.
fn shifted(page: &mut Value) {
    page["clips"][2]["position"] = json!("7/1");
}

/// L'agent a déplacé plan3 depuis la lecture : la garde le voit, rien
/// n'est écrit, la scène est relue, et la fenêtre le constate.
///
/// Les mutations qu'elle tue : le désaccord de la garde ignoré, et le
/// `move` part ; la garde qui ne compare que l'identifiant des clips
/// (`domain/edit/guard.rs`) ; la relecture sautée sur une garde en
/// désaccord.
#[test]
fn a_guard_that_disagrees_writes_nothing_and_rereads() -> TestResult {
    fn moved_by_the_agent(method: &str, params: &Value) -> Reply {
        match params["name"].as_str() {
            Some("timeline_inspect") => served(shifted),
            _ => accepting(method, params),
        }
    }
    let mut bench = Bench::ready(moved_by_the_agent)?;
    let expected = Delivery::Wrote {
        said: Some(Said::Stale),
        scene: scene_of(page(shifted)?)?,
    };
    assert_eq!(bench.ask(Call::Write(move_plan3()?))?, expected);
    let session = [
        "project_open",
        "timeline_inspect",
        "timeline_inspect",
        "media_list",
        "project_close",
    ];
    assert_eq!(bench.asked(), session);
    assert_eq!(
        bench.arguments("timeline_inspect"),
        [guard_plan3(), inspect(None)]
    );
    Ok(())
}

/// Un fondu sur la coupe de 6 s : plan2 et plan3, bout à bout sur V1, se
/// relisent d'une seule lecture, de 3 s à 9 s.
///
/// Les mutations qu'il tue, dans `domain/edit/guard.rs` : une lecture par
/// clip ; l'intervalle du premier clip seul ; le second clip oublié.
#[test]
fn a_cut_is_guarded_by_one_reading_over_both_its_clips() -> TestResult {
    let mut bench = Bench::ready(accepting)?;
    let fade = Edit {
        op: Op::Fade {
            track: TrackId("4".to_owned()),
            at: Timecode::new(6, 1)?,
            duration: Timecode::new(1, 12)?,
            kind: svarog_timeline::TransitionKind::CrossFade,
        },
        guard: vec![placed("4", "7", 3, 3)?, placed("4", "8", 6, 3)?],
    };
    assert!(matches!(
        bench.ask(Call::Write(fade))?,
        Delivery::Wrote { said: None, .. }
    ));
    let guard =
        json!({ "track_id": "4", "range": { "start": "3/1", "duration": "6/1" }, "limit": 100 });
    assert_eq!(bench.arguments("timeline_inspect"), [guard, inspect(None)]);
    Ok(())
}

/// Plan3 lié à la voix : chaque piste se relit sur l'intervalle de son
/// clip, V1 puis Voix, dans l'ordre de la garde.
///
/// Les mutations qu'il tue : la garde relue sans `track_id`, toutes pistes
/// d'un coup (`client/write/request.rs`) ; dans `domain/edit/guard.rs`, le
/// membre oublié, ou les deux clips relus sur la seule piste du premier,
/// sur l'intervalle qui les couvre.
#[test]
fn a_linked_member_is_guarded_on_its_own_track() -> TestResult {
    let mut bench = Bench::ready(accepting)?;
    let mut linked = move_plan3()?;
    linked.guard.push(placed("5", "9", 1, 10)?);
    assert!(matches!(
        bench.ask(Call::Write(linked))?,
        Delivery::Wrote { said: None, .. }
    ));
    let voice =
        json!({ "track_id": "5", "range": { "start": "1/1", "duration": "10/1" }, "limit": 100 });
    let readings = [guard_plan3(), voice, inspect(None)];
    assert_eq!(bench.arguments("timeline_inspect"), readings);
    Ok(())
}

/// Les quatre valeurs d'un clip lu en `[start, start + duration)`, lu dans
/// son média depuis `from`, en secondes entières ou en moitiés.
fn times(start: i64, duration: i64, from: (i64, u32)) -> Result<Times, Box<dyn StdError>> {
    let length = Timecode::new(duration, 1)?;
    Ok(Times {
        span: TimeRange::new(Timecode::new(start, 1)?, length)?,
        source: TimeRange::new(Timecode::new(from.0, from.1)?, length)?,
    })
}

/// Ce qu'un rognage de plan3 a lu : plan3 en [6, 9), lu depuis 1/2 s, et
/// la voix en [1, 11), lue depuis zéro, quand ils sont liés.
fn seen(linked: bool) -> Result<Seen, Box<dyn StdError>> {
    let voice = (ItemId("9".to_owned()), times(1, 10, (0, 1))?);
    Ok(Seen {
        clip: times(6, 3, (1, 2))?,
        links: if linked { vec![voice] } else { Vec::new() },
    })
}

/// `seen` sur le fil : plan3, puis la voix dans `links` s'ils sont liés.
fn seen_wire(linked: bool) -> Value {
    let voice = json!({
        "clip_id": "9", "position": "1/1", "duration": "10/1",
        "source": { "start": "0/1", "duration": "10/1" },
    });
    json!({
        "position": "6/1", "duration": "3/1",
        "source": { "start": "1/2", "duration": "3/1" },
        "links": if linked { vec![voice] } else { Vec::new() },
    })
}

/// Chaque opération que la fenêtre propose : le `move` de plan3, ses deux
/// rognages, seul puis lié à la voix, une coupe, la coupe de toutes les
/// pistes, un fondu.
fn ops() -> Result<Vec<Op>, Box<dyn StdError>> {
    let (plan3, v1) = (ItemId("8".to_owned()), TrackId("4".to_owned()));
    let trim = |edge, delta, seen| Op::Trim {
        clip: plan3.clone(),
        edge,
        delta,
        seen,
    };
    Ok(vec![
        move_plan3()?.op,
        trim(Edge::In, Timecode::new(7, 24)?, seen(false)?),
        trim(Edge::Out, Timecode::new(-1, 24)?, seen(true)?),
        Op::Split {
            track: v1.clone(),
            at: Timecode::new(15, 2)?,
        },
        Op::SplitAll {
            at: Timecode::new(151, 24)?,
        },
        Op::Fade {
            track: v1.clone(),
            at: Timecode::new(6, 1)?,
            duration: Timecode::new(1, 12)?,
            kind: svarog_timeline::TransitionKind::CrossFade,
        },
        Op::Fade {
            track: v1,
            at: Timecode::new(3, 1)?,
            duration: Timecode::new(1, 2)?,
            kind: svarog_timeline::TransitionKind::PushFromBottom,
        },
    ])
}

/// Chaque opération, écrite comme `timeline_edit` la lit : `op` en tête,
/// les identifiants tels que le serveur les a écrits, les temps en
/// `"num/den"`, le rognage en `plain` avec ce que la scène a lu du clip et
/// de son groupe, la coupe de toutes les pistes sans en nommer aucune, le
/// fondu en `cross_fade`, une forme de la bibliothèque sous son mot du
/// fil (SV-444).
///
/// Les mutations qu'il tue, dans `client/write/request.rs` : les deux
/// bornes échangées ; le rognage en `ripple` ; un fondu au noir ; un temps
/// écrit par son affichage (`00:00:06.291`) ; `seen` oublié, ses membres
/// oubliés, ou un membre sans son identifiant ; la coupe de toutes les
/// pistes écrite en `split`.
#[test]
fn each_op_leaves_in_the_form_timeline_edit_reads() -> TestResult {
    let mut bench = Bench::ready(accepting)?;
    for op in ops()? {
        let edit = Edit {
            op,
            guard: move_plan3()?.guard,
        };
        bench.ask(Call::Write(edit))?;
    }
    let wire = [
        move_wire(),
        json!({ "op": "trim", "clip_id": "8", "edge": "in", "delta": "7/24", "mode": "plain",
                "seen": seen_wire(false) }),
        json!({ "op": "trim", "clip_id": "8", "edge": "out", "delta": "-1/24", "mode": "plain",
                "seen": seen_wire(true) }),
        json!({ "op": "split", "track_id": "4", "at": "15/2" }),
        json!({ "op": "split_all", "at": "151/24" }),
        json!({
            "op": "set_transition", "track_id": "4", "at": "6/1",
            "kind": "cross_fade", "duration": "1/12",
        }),
        json!({
            "op": "set_transition", "track_id": "4", "at": "3/1",
            "kind": "push_from_bottom", "duration": "1/2",
        }),
    ];
    assert_eq!(bench.arguments("timeline_edit"), wire);
    Ok(())
}

/// Ce que le serveur rend après que l'agent a déplacé plan3 en 12 s sur
/// V1 : rien sur [6, 9), puis V1 entière en deux pages, plan3 sur la
/// seconde.
fn moved_along_v1(method: &str, params: &Value) -> Reply {
    let arguments = &params["arguments"];
    if params["name"] != "timeline_inspect" || arguments["track_id"] != "4" {
        return accepting(method, params);
    }
    if arguments.get("range").is_some() {
        return served(|page| page["clips"] = json!([]));
    }
    match arguments["cursor"].as_str() {
        None => served(|page| {
            if let Some(clips) = page["clips"].as_array_mut() {
                clips.truncate(2);
            }
            page["next_cursor"] = json!("v1.2");
        }),
        Some(_) => served(|page| {
            let mut plan3 = page["clips"][2].take();
            plan3["position"] = json!("12/1");
            page["clips"] = json!([plan3]);
        }),
    }
}

/// Plan3 déplacé en 12 s sur V1 depuis la lecture : la relecture de la
/// garde, sur [6, 9), ne le rend pas. V1 se relit alors entière, page
/// après page, sa piste nommée à chacune ; plan3 y est, et le rognage
/// part, que le serveur juge par `seen`.
///
/// Les mutations qu'elle tue : la piste jamais relue entière
/// (`client/write.rs`), où la garde dit « projet modifié » sans rien
/// écrire ; la piste oubliée des pages qui suivent la première
/// (`client/read.rs`).
#[test]
fn a_trim_whose_clip_left_the_range_rereads_its_track_page_after_page() -> TestResult {
    let mut bench = Bench::ready(moved_along_v1)?;
    let trim = Edit {
        op: Op::Trim {
            clip: ItemId("8".to_owned()),
            edge: Edge::In,
            delta: Timecode::new(7, 24)?,
            seen: seen(false)?,
        },
        guard: vec![placed("4", "8", 6, 3)?],
    };
    assert!(matches!(
        bench.ask(Call::Write(trim))?,
        Delivery::Wrote { said: None, .. }
    ));
    let first = json!({ "track_id": "4", "limit": 100 });
    let second = json!({ "track_id": "4", "limit": 100, "cursor": "v1.2" });
    let readings = [guard_plan3(), first, second, inspect(None)];
    assert_eq!(bench.arguments("timeline_inspect"), readings);
    assert_eq!(bench.arguments("timeline_edit").len(), 1);
    Ok(())
}
