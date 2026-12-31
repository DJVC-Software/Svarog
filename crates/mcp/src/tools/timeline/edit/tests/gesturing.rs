//! Les trois gestes de SV-274 sur un éditeur bâti à la main : ce que
//! chacun écrit en un pas, ce qu'il rend, ce qu'il fait d'une piste
//! verrouillée, le rang immobile quand il n'écrit rien, et ce que la
//! frontière refuse de ses listes. Le retour d'un seul `timeline_undo`, la
//! reprise et le refus sur la troisième de quatre coupes sont dans
//! `grouped.rs`, sur une session.
//!
//! La timeline est [`fixtures::multitrack`] : « V1 » porte deux plans en
//! `[0, 2)` et `[2, 5)`, « A1 » une voix en `[0, 5)`, « Titres » des
//! calques et aucun clip.

use std::error::Error as StdError;

use serde::Serialize;
use serde_json::{Value, json};
use svarog_timeline::{ClipId, Editor, Timecode, fixtures};

use super::{TestResult, created, edit, editing, page, refusal};

/// La forme décimale de `id`, telle que l'agent l'écrit.
fn written(id: impl Serialize) -> Result<String, Box<dyn StdError>> {
    Ok(serde_json::to_value(id)?.to_string())
}

/// Les clips de la piste de rang `rank`, par position croissante.
fn on(editor: &Editor, rank: usize) -> Vec<(Timecode, ClipId)> {
    editor
        .timeline()
        .tracks()
        .get(rank)
        .map_or_else(Vec::new, |track| {
            track
                .clips()
                .values()
                .map(|clip| (clip.position, clip.id))
                .collect()
        })
}

/// L'identifiant de la piste de rang `rank`, écrit.
fn track(editor: &Editor, rank: usize) -> Result<String, Box<dyn StdError>> {
    let track = editor
        .timeline()
        .tracks()
        .get(rank)
        .ok_or("piste absente")?;
    written(track.id())
}

/// `n` secondes.
fn seconds(n: i64) -> Result<Timecode, Box<dyn StdError>> {
    Ok(Timecode::new(n, 1)?)
}

/// Sans `track_ids`, en 1 s : le premier plan de « V1 » et la voix de
/// « A1 » sont coupés, « Titres » n'a rien à couper. Les moitiés sont
/// rendues piste par piste, la gauche gardant l'identifiant du clip coupé.
#[test]
fn split_all_without_tracks_cuts_every_track_the_instant_crosses() -> TestResult {
    let (mut editor, catalog) = editing(fixtures::multitrack()?)?;
    let (shot, voice) = (on(&editor, 0)[0].1, on(&editor, 1)[0].1);
    let response = edit(
        &mut editor,
        &catalog,
        json!({ "op": "split_all", "at": "1/1" }),
    )?;
    let halves = created(&response);
    assert_eq!(halves.len(), 4, "{response}");
    assert_eq!(halves[0], written(shot)?);
    assert_eq!(halves[2], written(voice)?);
    assert_eq!(response["history_position"], json!(1), "un pas");
    let starts = |rank| {
        on(&editor, rank)
            .into_iter()
            .map(|(at, _)| at)
            .collect::<Vec<_>>()
    };
    assert_eq!(starts(0), [seconds(0)?, seconds(1)?, seconds(2)?]);
    assert_eq!(starts(1), [seconds(0)?, seconds(1)?]);
    Ok(())
}

/// Nommée seule, « A1 » est coupée, et « V1 », que l'instant traverse
/// aussi, ne l'est pas. En 2 s, « V1 » a sa coupe : elle n'est pas coupée
/// même nommée, et seule la voix rend ses moitiés.
#[test]
fn split_all_cuts_only_the_named_tracks_the_instant_crosses() -> TestResult {
    let (mut editor, catalog) = editing(fixtures::multitrack()?)?;
    let shots = on(&editor, 0);
    let audio = track(&editor, 1)?;
    let only = json!({ "op": "split_all", "at": "1/1", "track_ids": [audio] });
    assert_eq!(created(&edit(&mut editor, &catalog, only)?).len(), 2);
    assert_eq!(on(&editor, 0), shots, "« V1 » non nommée");
    let video = track(&editor, 0)?;
    let on_cut = json!({ "op": "split_all", "at": "2/1", "track_ids": [video, audio] });
    assert_eq!(created(&edit(&mut editor, &catalog, on_cut)?).len(), 2);
    assert_eq!(on(&editor, 0), shots, "« V1 » sur sa coupe");
    assert_eq!(on(&editor, 1).len(), 3);
    Ok(())
}

/// « A1 » verrouillée. Nommée, elle fait refuser le geste en
/// `track_locked`, et rien n'est coupé, « V1 » comprise. Sans `track_ids`,
/// elle est sautée, comme `extract` saute les pistes verrouillées : seule
/// « V1 » est coupée.
#[test]
fn split_all_skips_a_locked_track_unless_it_is_named() -> TestResult {
    let (mut editor, catalog) = editing(fixtures::multitrack()?)?;
    let audio = editor
        .timeline()
        .tracks()
        .get(1)
        .ok_or("piste absente")?
        .id();
    editor.set_locked(audio, true)?;
    let voice = on(&editor, 1);
    let before = page(&editor)?;
    let named = json!({
        "op": "split_all",
        "at": "1/1",
        "track_ids": [track(&editor, 0)?, written(audio)?],
    });
    let refused = refusal(&mut editor, &catalog, named)?;
    assert_eq!(refused.code, "track_locked", "{refused:?}");
    assert_eq!(page(&editor)?, before, "rien de coupé");
    let every = json!({ "op": "split_all", "at": "1/1" });
    let response = edit(&mut editor, &catalog, every)?;
    assert_eq!(created(&response).len(), 2, "{response}");
    assert_eq!(on(&editor, 0).len(), 3, "« V1 » coupée");
    assert_eq!(on(&editor, 1), voice, "« A1 » intacte");
    Ok(())
}

/// Deux sélections vides, une liste de pistes vide, un instant que rien
/// ne traverse : chaque geste aboutit sans rien écrire ni rien rendre, et
/// `history_position` reste à zéro.
#[test]
fn a_gesture_that_writes_nothing_leaves_the_rank_where_it_was() -> TestResult {
    let (mut editor, catalog) = editing(fixtures::multitrack()?)?;
    let before = page(&editor)?;
    let calls = [
        json!({ "op": "ripple_delete_clips", "clip_ids": [] }),
        json!({ "op": "lift_clips", "clip_ids": [] }),
        json!({ "op": "split_all", "at": "1/1", "track_ids": [] }),
        json!({ "op": "split_all", "at": "7/1" }),
    ];
    for call in calls {
        let response = edit(&mut editor, &catalog, call.clone())?;
        assert_eq!(
            response["history_position"],
            json!(0),
            "{call} : {response}"
        );
        assert_eq!(created(&response), Vec::<String>::new(), "{call}");
    }
    assert_eq!(page(&editor)?, before);
    Ok(())
}

/// Le premier plan et la voix retirés d'un geste : en refermant, le second
/// plan avance en zéro ; en laissant les trous, il reste en 2 s. Chaque
/// geste est un pas.
#[test]
fn a_selection_is_removed_in_one_step_closing_or_leaving_its_gaps() -> TestResult {
    for (op, kept) in [("ripple_delete_clips", 0), ("lift_clips", 2)] {
        let (mut editor, catalog) = editing(fixtures::multitrack()?)?;
        let (shots, voice) = (on(&editor, 0), on(&editor, 1)[0].1);
        let selection = [written(shots[0].1)?, written(voice)?];
        let response = edit(
            &mut editor,
            &catalog,
            json!({ "op": op, "clip_ids": selection }),
        )?;
        assert_eq!(response["history_position"], json!(1), "{op} : {response}");
        assert_eq!(on(&editor, 0), [(seconds(kept)?, shots[1].1)], "{op}");
        assert_eq!(on(&editor, 1), [], "{op}");
    }
    Ok(())
}

/// Un clip nommé deux fois : le premier retrait a écrit quand le second
/// refuse, et rien n'en reste ; la page relue est celle d'avant.
#[test]
fn a_clip_named_twice_refuses_the_selection_and_writes_nothing() -> TestResult {
    let (mut editor, catalog) = editing(fixtures::multitrack()?)?;
    let before = page(&editor)?;
    let (shot, voice) = (written(on(&editor, 0)[0].1)?, written(on(&editor, 1)[0].1)?);
    let twice = json!({ "op": "lift_clips", "clip_ids": [shot, voice, shot] });
    let refused = refusal(&mut editor, &catalog, twice)?;
    assert_eq!(refused.code, "unknown_clip", "{refused:?}");
    assert_eq!(page(&editor)?, before);
    Ok(())
}

/// Chaque liste et l'instant sont lus à la frontière, et le refus nomme le
/// paramètre fautif.
#[test]
fn the_lists_and_the_instant_are_read_at_the_boundary() -> TestResult {
    let (mut editor, catalog) = editing(fixtures::multitrack()?)?;
    let cases: [(Value, &str, &str); 4] = [
        (
            json!({ "op": "split_all", "at": "1,5" }),
            "invalid_time",
            "at",
        ),
        (
            json!({ "op": "split_all", "at": "1/1", "track_ids": ["01"] }),
            "invalid_id",
            "track_ids",
        ),
        (
            json!({ "op": "ripple_delete_clips", "clip_ids": ["x"] }),
            "invalid_id",
            "clip_ids",
        ),
        (
            json!({ "op": "lift_clips", "clip_ids": ["-1"] }),
            "invalid_id",
            "clip_ids",
        ),
    ];
    for (arguments, code, parameter) in cases {
        let refused = refusal(&mut editor, &catalog, arguments)?;
        assert_eq!(refused.code, code, "{refused:?}");
        let details = refused.details.ok_or("refus sans détails")?;
        assert_eq!(details["parameter"], json!(parameter), "{details}");
    }
    Ok(())
}
