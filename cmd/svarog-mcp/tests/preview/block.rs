//! L'image et la lecture du contenu d'un bloc contre le vrai serveur
//! (SV-551) : `preview {block}` montre le contenu du bloc, depuis zéro,
//! et non la timeline du projet au même instant.
//!
//! Deux mires unies, sans perte : rouge sur V1 du projet de 0 à 2 s,
//! bleue sur V2 de 3 à 5 s, faite un bloc. À une demi-seconde, le projet
//! montre le rouge ; le contenu du bloc, à sa demi-seconde, le bleu.

use std::fs::File;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};

use serde_json::{Value, json};
use svarog_timeline::Timecode;

use crate::agent::{Agent, Outcome, written};
use crate::client::TestResult;
use crate::machine::{Machine, machine};
use crate::test_dir;

/// Une mire unie `color`, trois secondes, 1920 × 1080 à 25 i/s, sans
/// perte, écrite dans `dir`.
fn plain(machine: &Machine, dir: &Path, color: &str) -> Outcome<PathBuf> {
    let media = dir.join(format!("{color}.mkv"));
    let output = Command::new(machine.binaries().ffmpeg())
        .args(["-hide_banner", "-loglevel", "error", "-y", "-f", "lavfi"])
        .arg("-i")
        .arg(format!("color=c={color}:s=1920x1080:r=25:d=3"))
        .args(["-c:v", "ffv1"])
        .arg(&media)
        .stdin(Stdio::null())
        .output()?;
    if !output.status.success() {
        return Err(format!("mire {color} : {}", String::from_utf8_lossy(&output.stderr)).into());
    }
    Ok(media)
}

/// `media` posé de `at` à deux secondes plus loin sur une piste neuve
/// `name` : l'identifiant du clip.
fn laid(agent: &mut Agent, media: &Path, (name, at): (&str, &str)) -> Outcome<String> {
    let media_id = agent.import(media)?;
    let added = agent.done(
        "timeline_edit",
        &json!({ "op": "add_track", "kind": "video", "name": name }),
    )?;
    let track = added["created_track_ids"][0].clone();
    let source = json!({ "media_id": media_id, "start": "0/1", "duration": "2/1" });
    let inserted = agent.done(
        "timeline_edit",
        &json!({ "op": "insert", "track_id": track, "at": at, "source": source }),
    )?;
    let clip = inserted["created_clip_ids"][0]
        .as_str()
        .ok_or("clip absent")?;
    Ok(clip.to_owned())
}

/// Le projet des deux mires sous `dir`, la bleue faite un bloc :
/// l'identifiant du média de la rouge, et celui du bloc.
fn stacked(agent: &mut Agent, machine: &Machine, dir: &Path) -> Outcome<(String, String)> {
    agent.project(dir)?;
    laid(agent, &plain(machine, dir, "red")?, ("V1", "0/1"))?;
    let blue = laid(agent, &plain(machine, dir, "blue")?, ("V2", "3/1"))?;
    agent.done(
        "timeline_edit",
        &json!({ "op": "nest", "clip_ids": [blue] }),
    )?;
    let listed = agent.done("media_list", &json!({}))?;
    let rows = listed["media"].as_array().cloned().unwrap_or_default();
    let id = |row: Option<&Value>| row.and_then(|row| row["id"].as_str()).map(str::to_owned);
    let block = id(rows.iter().find(|row| row.get("nested").is_some()));
    let red = id(rows.iter().find(|row| row["file_name"] == "red.mkv"));
    Ok((
        red.ok_or("mire rouge absente")?,
        block.ok_or("bloc absent")?,
    ))
}

/// La couleur du pixel du centre de l'image que `preview` écrit en PNG
/// dans `dir` pour `arguments`.
fn center(agent: &mut Agent, dir: &Path, arguments: &Value) -> Outcome<[u8; 3]> {
    let output = dir.join("centre.png");
    let mut arguments = arguments.clone();
    arguments["output"] = json!(written(&output));
    agent.done("preview", &arguments)?;
    let mut reader =
        png::Decoder::new(std::io::BufReader::new(File::open(&output)?)).read_info()?;
    let mut buffer = vec![0; reader.output_buffer_size().ok_or("taille inconnue")?];
    let info = reader.next_frame(&mut buffer)?;
    let channels = info.color_type.samples();
    let at = (info.height as usize / 2 * info.width as usize + info.width as usize / 2) * channels;
    Ok([buffer[at], buffer[at + 1], buffer[at + 2]])
}

/// LE CRITÈRE : au même instant, `preview` montre le rouge du projet,
/// et, avec `block`, le bleu du contenu du bloc ; la réponse nomme le
/// bloc.
///
/// Mutation qu'elle tue, dans `tools/preview/sight.rs` : le bloc lu
/// comme la timeline du projet.
#[test]
fn the_frame_of_a_block_is_its_content_not_the_project() -> TestResult {
    let Some(machine) = machine("preview_block_frame")? else {
        return Ok(());
    };
    let dir = test_dir("bloc-image")?;
    let mut agent = Agent::start(&dir)?;
    let (_, block) = stacked(&mut agent, &machine, &dir)?;
    let project = center(&mut agent, &dir, &json!({ "op": "frame", "at": "1/2" }))?;
    let inside = json!({ "op": "frame", "at": "1/2", "block": block });
    let content = center(&mut agent, &dir, &inside)?;
    let image = agent.preview(&inside)?;
    agent.end()?;
    assert!(
        project[0] > 200 && project[2] < 50,
        "le projet : {project:?}"
    );
    assert!(content[2] > 200 && content[0] < 50, "le bloc : {content:?}");
    assert_eq!(image.report["block"], json!(block), "{}", image.report);
    assert_eq!(image.report["media_id"], json!(null), "{}", image.report);
    Ok(())
}

/// LE CRITÈRE : la lecture d'un bloc est celle de son contenu, sur sa
/// durée à lui, deux secondes, et non les cinq du projet.
///
/// Mutation qu'elle tue, dans `tools/preview/play/take.rs` : le bloc
/// ignoré, le projet lu à sa place.
#[test]
fn the_play_of_a_block_reads_its_content_over_its_own_length() -> TestResult {
    let Some(machine) = machine("preview_block_play")? else {
        return Ok(());
    };
    let dir = test_dir("bloc-lecture")?;
    let mut agent = Agent::start(&dir)?;
    let (_, block) = stacked(&mut agent, &machine, &dir)?;
    let project = agent.done("preview", &json!({ "op": "play", "live": true }))?;
    let asked = json!({ "op": "play", "live": true, "block": block });
    let inside = agent.done("preview", &asked)?;
    agent.end()?;
    let length = |answer: &Value| serde_json::from_value::<Timecode>(answer["duration"].clone());
    assert_eq!(length(&project)?, Timecode::new(5, 1)?, "{project}");
    assert_eq!(length(&inside)?, Timecode::new(2, 1)?, "{inside}");
    assert_ne!(inside["pieces"], project["pieces"]);
    Ok(())
}

/// LE CRITÈRE : `block` ne va ni avec `media_id` ni avec
/// `subtitle_language`, et un média qui n'est pas un bloc est refusé.
#[test]
fn a_block_beside_a_media_or_subtitles_or_no_block_is_refused() -> TestResult {
    let Some(machine) = machine("preview_block_refused")? else {
        return Ok(());
    };
    let dir = test_dir("bloc-refus")?;
    let mut agent = Agent::start(&dir)?;
    let (red, block) = stacked(&mut agent, &machine, &dir)?;
    let frame = |extra: Value| {
        let mut arguments = json!({ "op": "frame", "at": "0/1", "block": block });
        if let (Some(arguments), Value::Object(extra)) = (arguments.as_object_mut(), extra) {
            arguments.extend(extra);
        }
        arguments
    };
    let beside_media = agent.refused("preview", &frame(json!({ "media_id": red })))?;
    let beside_words = agent.refused("preview", &frame(json!({ "subtitle_language": "fr" })))?;
    let played = json!({ "op": "play", "block": block, "subtitle_language": "fr" });
    let beside_play = agent.refused("preview", &played)?;
    let no_block = json!({ "op": "frame", "at": "0/1", "block": red });
    let refused = agent.result("preview", &no_block)?;
    agent.end()?;
    assert_eq!(beside_media, "exclusive_params");
    assert_eq!(beside_words, "exclusive_params");
    assert_eq!(beside_play, "exclusive_params");
    assert!(refused.to_string().contains("not_a_block"), "{refused}");
    Ok(())
}
