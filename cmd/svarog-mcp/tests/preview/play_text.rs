//! Les titres dessinés par la fenêtre (SV-470), contre le vrai serveur :
//! `play` avec `live_text` rend les morceaux sans les titres, et un titre
//! retapé n'y rend plus rien. Le temps entre la frappe validée et une
//! lecture prête se mesure des deux côtés, les morceaux refaits (avant)
//! et les titres ôtés (après) : la PR le rapporte.

use std::fs;
use std::thread;
use std::time::{Duration, Instant};

use serde_json::{Value, json};
use svarog_render::FontIndex;

use crate::agent::{Agent, Outcome};
use crate::client::TestResult;
use crate::machine::{fixture, machine};
use crate::play::{PATIENCE, renders};
use crate::{FIXTURE, test_dir};

/// `play` avec `live` et `live_text` à `lettered`, rappelé jusqu'à ce que
/// tout soit prêt : sa réponse.
fn ready(agent: &mut Agent, lettered: bool) -> Outcome<Value> {
    let deadline = Instant::now() + PATIENCE;
    let ask = json!({ "op": "play", "live": true, "live_text": lettered });
    loop {
        let answer = agent.done("preview", &ask)?;
        if answer["status"] == "ready" {
            return Ok(answer);
        }
        if answer["status"] != "rendering" || Instant::now() > deadline {
            return Err(format!("play ne finit pas : {answer}").into());
        }
        thread::sleep(Duration::from_millis(20));
    }
}

/// Quatre secondes de la fixture sur V1, et un titre sur Titres de 0 à
/// 4 s : son identifiant.
fn titled(agent: &mut Agent, dir: &std::path::Path) -> Outcome<String> {
    agent.project(dir)?;
    let media_id = agent.import(&fixture(FIXTURE, dir)?)?;
    let tracks = json!({ "op": "batch", "ops": [
        { "op": "add_track", "kind": "video", "name": "V1" },
        { "op": "add_track", "kind": "text", "name": "Titres" },
    ] });
    let added = agent.done("timeline_edit", &tracks)?;
    let video = added["created_track_ids"][0]
        .as_str()
        .ok_or("piste absente")?;
    let source = json!({ "media_id": media_id, "start": "0/1", "duration": "4/1" });
    let insert = json!({ "op": "insert", "track_id": video, "at": "0/1", "source": source });
    agent.done("timeline_edit", &insert)?;
    let create = json!({
        "op": "create", "track": "Titres", "content": "Titre",
        "range": { "start": "0/1", "duration": "4/1" },
        "style": { "font_family": family()?, "size_px": 72, "align": "center" },
    });
    let created = agent.done("text_layer_edit", &create)?;
    let id = created["created_layer_ids"][0]
        .as_str()
        .ok_or("calque absent")?;
    Ok(id.to_owned())
}

/// La première famille d'épreuve du poste, comme
/// `review/montage.rs` la choisit.
fn family() -> Outcome<&'static str> {
    let index = FontIndex::detect();
    ["Arial", "Liberation Sans", "DejaVu Sans", "Noto Sans"]
        .into_iter()
        .find(|family| index.resolve(family).is_some())
        .ok_or_else(|| "aucune police d'épreuve sur ce poste".into())
}

/// Le temps du titre `id` retapé en `content` à la lecture prête.
fn retyped(agent: &mut Agent, (id, content): (&str, &str), lettered: bool) -> Outcome<Duration> {
    let update = json!({ "op": "update", "layer_id": id, "content": content });
    let started = Instant::now();
    agent.done("text_layer_edit", &update)?;
    ready(agent, lettered)?;
    Ok(started.elapsed())
}

/// LE CRITÈRE côté serveur : sous `live_text`, un titre retapé ne rend
/// rien et la réponse garde ses morceaux ; sans lui, ils sont refaits.
///
/// Mutation qu'elle tue : les morceaux qui gardent leurs titres sous
/// `live_text` (`tools/preview/play/letters.rs`).
#[test]
// Les deux temps se disent au journal de test : la PR les rapporte.
#[allow(clippy::print_stderr)]
fn a_retyped_title_renders_nothing_under_live_text() -> TestResult {
    let Some(_machine) = machine("preview_play_text")? else {
        return Ok(());
    };
    let dir = test_dir("lecture-titres")?;
    let mut agent = Agent::start(&dir)?;
    let id = titled(&mut agent, &dir)?;
    ready(&mut agent, false)?;
    let rendered = retyped(&mut agent, (&id, "Titre retapé"), false)?;
    let first = ready(&mut agent, true)?;
    let before = renders(&mut agent)?;
    let answered = retyped(&mut agent, (&id, "Titre retapé deux fois"), true)?;
    assert_eq!(renders(&mut agent)?, before, "rien rendu sous live_text");
    assert_eq!(ready(&mut agent, true)?["pieces"], first["pieces"]);
    eprintln!(
        "SV-470 : titre retapé → lecture prête : morceaux refaits {} ms, titres ôtés {} ms",
        rendered.as_millis(),
        answered.as_millis()
    );
    agent.end()?;
    let _ = fs::remove_dir_all(&dir);
    Ok(())
}
