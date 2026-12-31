//! La lecture mixée par la fenêtre (SV-469), contre le vrai serveur :
//! `play` avec `live` rend les sources décodées du montage et ses
//! morceaux d'image, sans rendre de son ; un geste sur le son n'y rend
//! rien. Le temps entre un changement de volume et une lecture qui
//! l'entend se mesure des deux côtés, le son entier rendu (avant) et le
//! son mixé (après) : la PR le rapporte.

use std::fs;
use std::path::Path;
use std::thread;
use std::time::{Duration, Instant};

use serde_json::{Value, json};

use crate::agent::{Agent, Outcome};
use crate::client::TestResult;
use crate::machine::{fixture, machine};
use crate::play::{PATIENCE, played, renders};
use crate::{FIXTURE, test_dir};

/// `play` avec `live` rappelé jusqu'à ce que tout soit prêt : sa réponse.
fn live(agent: &mut Agent) -> Outcome<Value> {
    let deadline = Instant::now() + PATIENCE;
    loop {
        let answer = agent.done("preview", &json!({ "op": "play", "live": true }))?;
        if answer["status"] == "ready" {
            return Ok(answer);
        }
        if answer["status"] != "rendering" || Instant::now() > deadline {
            return Err(format!("play live ne finit pas : {answer}").into());
        }
        thread::sleep(Duration::from_millis(20));
    }
}

/// Un projet neuf sous `dir`, quatre secondes de `media` sur une piste :
/// la piste.
fn laid(agent: &mut Agent, dir: &Path, media: &Path) -> Outcome<String> {
    agent.project(dir)?;
    let media_id = agent.import(media)?;
    let added = agent.done(
        "timeline_edit",
        &json!({ "op": "add_track", "kind": "video", "name": "V1" }),
    )?;
    let track = added["created_track_ids"][0]
        .as_str()
        .ok_or("piste absente")?;
    let source = json!({ "media_id": media_id, "start": "0/1", "duration": "4/1" });
    agent.done(
        "timeline_edit",
        &json!({ "op": "insert", "track_id": track, "at": "0/1", "source": source }),
    )?;
    Ok(track.to_owned())
}

/// Le temps qu'une lecture prend, du volume de `track` posé à `volume`
/// jusqu'à la réponse prête de `play`.
fn after_volume(
    agent: &mut Agent,
    (track, volume): (&str, u32),
    play: fn(&mut Agent) -> Outcome<Value>,
) -> Outcome<(Value, Duration)> {
    let edit = json!({ "op": "set_track", "track_id": track, "volume": volume });
    let started = Instant::now();
    agent.done("timeline_edit", &edit)?;
    let answer = play(agent)?;
    Ok((answer, started.elapsed()))
}

/// LE CRITÈRE côté serveur : la lecture en direct ne rend que l'image, et
/// donne la source décodée en PCM 48 kHz ; un changement de volume n'y
/// rend plus rien, là où la lecture d'un seul tenant rend tout le son.
///
/// Mutations qu'elle tue : le son rendu malgré `live`, la source décodée
/// à nouveau quand seul le mix change (`tools/preview/play.rs`,
/// `tools/preview/play/sources.rs`).
#[test]
// Les deux temps se disent au journal de test : la PR les rapporte.
#[allow(clippy::print_stderr)]
fn a_live_play_gives_decoded_sources_and_a_volume_change_renders_nothing() -> TestResult {
    let Some(_machine) = machine("preview_play_live")? else {
        return Ok(());
    };
    let dir = test_dir("lecture-direct")?;
    let media = fixture(FIXTURE, &dir)?;
    let mut agent = Agent::start(&dir)?;
    let track = laid(&mut agent, &dir, &media)?;
    let first = live(&mut agent)?;
    assert!(first.get("sound").is_none(), "un son rendu : {first}");
    assert!(first["stem"].is_null(), "une tige : {first}");
    let source = first["sources"][0]["file"]
        .as_str()
        .ok_or("source absente")?;
    assert!(fs::metadata(source)?.len() > 0);
    assert_eq!(renders(&mut agent)?, 2, "les deux morceaux de l'image");
    played(&mut agent)?;
    let (_, rendered) = after_volume(&mut agent, (&track, 50), played)?;
    let renders_before = renders(&mut agent)?;
    let (mixed, answered) = after_volume(&mut agent, (&track, 70), live)?;
    assert_eq!(renders(&mut agent)?, renders_before, "rien rendu en direct");
    assert_eq!(mixed["sources"], first["sources"]);
    assert_eq!(mixed["pieces"], first["pieces"]);
    eprintln!(
        "SV-469 : volume changé → lecture prête : son entier rendu {} ms, en direct {} ms",
        rendered.as_millis(),
        answered.as_millis()
    );
    agent.end()?;
    let _ = fs::remove_dir_all(&dir);
    Ok(())
}
