//! L'op `play` contre le vrai serveur (SV-366) : le montage rendu une fois
//! dans le répertoire frère du projet, puis rendu tel quel tant qu'il ne
//! change pas.

use std::fs;
use std::path::PathBuf;
use std::thread;
use std::time::{Duration, Instant};

use serde_json::{Value, json};
use svarog_timeline::Timecode;

use crate::agent::{Agent, Outcome};
use crate::client::TestResult;
use crate::machine::{fixture, machine};
use crate::{FIXTURE, test_dir};

/// Ce qu'un rendu de quatre secondes attend au plus.
pub(super) const PATIENCE: Duration = Duration::from_secs(120);

/// `play` rappelé jusqu'à ce que son fichier soit fini : sa réponse.
pub(super) fn played(agent: &mut Agent) -> Outcome<Value> {
    played_within(agent, PATIENCE)
}

/// La même, qui attend au plus `patience`.
pub(super) fn played_within(agent: &mut Agent, patience: Duration) -> Outcome<Value> {
    let deadline = Instant::now() + patience;
    loop {
        let answer = agent.done("preview", &json!({ "op": "play" }))?;
        if answer["status"] == "ready" {
            return Ok(answer);
        }
        if answer["status"] != "rendering" || Instant::now() > deadline {
            return Err(format!("play ne finit pas : {answer}").into());
        }
        thread::sleep(Duration::from_millis(100));
    }
}

/// `play` depuis `from` rappelé jusqu'à ce que la fenêtre puisse lire
/// (SV-454) : le son et le morceau qui montre `from` finis. Sa réponse.
pub(super) fn playable(agent: &mut Agent, from: &str) -> Outcome<Value> {
    let deadline = Instant::now() + PATIENCE;
    loop {
        let answer = agent.done("preview", &json!({ "op": "play", "from": from }))?;
        if readable(&answer, from)? {
            return Ok(answer);
        }
        if Instant::now() > deadline {
            return Err(format!("play ne devient pas lisible : {answer}").into());
        }
        thread::sleep(Duration::from_millis(20));
    }
}

/// La réponse `answer` se lit-elle depuis `from` : son son fini, et le
/// morceau qui montre `from` aussi ?
fn readable(answer: &Value, from: &str) -> Outcome<bool> {
    let from: Timecode = serde_json::from_value(json!(from))?;
    let pieces = answer["pieces"].as_array().ok_or("réponse sans morceaux")?;
    let mut shown = false;
    for piece in pieces {
        let start: Timecode = serde_json::from_value(piece["start"].clone())?;
        let end: Timecode = serde_json::from_value(piece["end"].clone())?;
        if start <= from && from < end {
            shown = piece["ready"] == true;
        }
    }
    Ok(shown && answer["sound"]["ready"] == true)
}

/// Les fichiers des morceaux d'une réponse, dans l'ordre.
pub(super) fn piece_files(answer: &Value) -> Outcome<Vec<PathBuf>> {
    let pieces = answer["pieces"].as_array().ok_or("réponse sans morceaux")?;
    pieces
        .iter()
        .map(|piece| {
            Ok(PathBuf::from(
                piece["file"].as_str().ok_or("morceau sans fichier")?,
            ))
        })
        .collect()
}

/// Le début et la fin de chaque morceau d'une réponse, tels qu'ils
/// s'affichent.
fn bounds(answer: &Value) -> Outcome<Vec<(&str, &str)>> {
    let pieces = answer["pieces"].as_array().ok_or("réponse sans morceaux")?;
    pieces
        .iter()
        .map(|piece| {
            let start = piece["start_display"].as_str().ok_or("début absent")?;
            let end = piece["end_display"].as_str().ok_or("fin absente")?;
            Ok((start, end))
        })
        .collect()
}

/// Le nombre de rendus que la file du serveur connaît.
pub(super) fn renders(agent: &mut Agent) -> Outcome<usize> {
    let page = agent.done("render_status", &json!({}))?;
    Ok(page["renders"].as_array().ok_or("page sans rendus")?.len())
}

/// LE CRITÈRE : une lecture sans changement depuis la précédente part
/// sans nouveau rendu — la réponse est la même, et la file ne compte pas
/// un rendu de plus que les trois de la première : les deux morceaux de
/// l'image (SV-449) et le son (SV-412), que la fenêtre lit sans
/// assemblage (SV-454). Les morceaux couvrent le montage, bout à bout,
/// sous le répertoire frère du projet.
///
/// Mutation qu'elle tue : l'empreinte tirée de l'instant de l'appel
/// (`tools/preview/play/take.rs`).
#[test]
fn a_second_play_of_an_unchanged_montage_renders_nothing() -> TestResult {
    let Some(_machine) = machine("preview_play_twice")? else {
        return Ok(());
    };
    let dir = test_dir("lecture")?;
    let media = fixture(FIXTURE, &dir)?;
    let mut agent = Agent::start(&dir)?;
    agent.montage(&dir, &media, 4)?;
    let first = played(&mut agent)?;
    assert_eq!(first["duration_display"], "00:00:04.000");
    assert_eq!(
        (&first["width"], &first["height"]),
        (&json!(1920), &json!(1080))
    );
    let playback = dir.join("apercu.svarog.d").join("playback");
    let sound = PathBuf::from(first["sound"]["file"].as_str().ok_or("son absent")?);
    for file in piece_files(&first)?.iter().chain([&sound]) {
        assert!(
            file.starts_with(&playback),
            "{} hors du répertoire",
            file.display()
        );
        assert!(fs::metadata(file)?.len() > 0);
    }
    assert_eq!(
        bounds(&first)?,
        [
            ("00:00:00.000", "00:00:02.000"),
            ("00:00:02.000", "00:00:04.000")
        ]
    );
    assert_eq!(renders(&mut agent)?, 3);
    let second = agent.done("preview", &json!({ "op": "play" }))?;
    assert_eq!(second, first);
    assert_eq!(renders(&mut agent)?, 3);
    agent.end()?;
    let _ = fs::remove_dir_all(&dir);
    Ok(())
}

/// Un montage changé se rend à nouveau, sous un autre nom ; défait, il
/// retrouve ses fichiers sans rendu. Une piste audio ajoutée ne change
/// que le son : un rendu de plus que les trois de la première lecture. Un marqueur, que le rendu ne lit pas,
/// ne change rien.
///
/// Mutations qu'elle tue : l'empreinte tirée de l'index des médias seul,
/// ou de la timeline écrite entière, compteur d'identifiants compris
/// (`tools/preview/play/take.rs`).
#[test]
fn a_changed_montage_renders_again_and_its_undo_finds_the_first_file() -> TestResult {
    let Some(_machine) = machine("preview_play_changed")? else {
        return Ok(());
    };
    let dir = test_dir("lecture-change")?;
    let media = fixture(FIXTURE, &dir)?;
    let mut agent = Agent::start(&dir)?;
    agent.montage(&dir, &media, 4)?;
    let first = played(&mut agent)?;
    let marker = json!({ "op": "set_marker", "at": "1/1", "label": "lu", "color": "red" });
    agent.done("timeline_edit", &marker)?;
    let after_marker = agent.done("preview", &json!({ "op": "play" }))?;
    assert_eq!(after_marker, first);
    let track = json!({ "op": "add_track", "kind": "audio", "name": "A9" });
    agent.done("timeline_edit", &track)?;
    let changed = agent.done("preview", &json!({ "op": "play" }))?;
    assert_eq!(changed["status"], "rendering");
    let second = played(&mut agent)?;
    assert_ne!(second["sound"], first["sound"]);
    assert_eq!(second["pieces"], first["pieces"]);
    agent.done("timeline_undo", &json!({}))?;
    let undone = agent.done("preview", &json!({ "op": "play" }))?;
    assert_eq!(undone, first);
    assert_eq!(renders(&mut agent)?, 4);
    agent.end()?;
    let _ = fs::remove_dir_all(&dir);
    Ok(())
}
