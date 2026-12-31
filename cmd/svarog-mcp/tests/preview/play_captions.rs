//! Les répliques que la fenêtre ne dessine pas (SV-479), contre le vrai
//! serveur : `play` avec `subtitle_cues` les incruste dans les seuls
//! morceaux qu'elles touchent, et une réplique que la fenêtre dessine,
//! corrigée, n'y rend rien.
//!
//! Le temps entre une correction et son affichage se mesure des deux
//! côtés : la réplique incrustée par le serveur, dont le morceau se refait
//! (avant), et la réplique dessinée par la fenêtre, qui n'attend que la
//! correction et sa relecture (après). La PR le rapporte.

use std::fs;
use std::thread;
use std::time::{Duration, Instant};

use serde_json::{Value, json};

use crate::agent::{Agent, Outcome};
use crate::client::TestResult;
use crate::machine::{fixture, machine};
use crate::play::{PATIENCE, renders};
use crate::{FIXTURE, test_dir};

/// Une réplique dans chacun des deux morceaux de quatre secondes.
const SRT: &str = "1\n00:00:00,500 --> 00:00:01,500\nBonjour\n\n\
                   2\n00:00:02,500 --> 00:00:03,500\nÀ demain\n";

/// `play` des titres et des sous-titres dessinés par la fenêtre, les
/// répliques de rangs `cues` laissées au serveur, rappelé jusqu'à ce que
/// tout soit prêt : sa réponse.
fn ready(agent: &mut Agent, cues: &[usize]) -> Outcome<Value> {
    let deadline = Instant::now() + PATIENCE;
    let ask = json!({ "op": "play", "live": true, "live_text": true,
        "subtitle_language": "fr", "subtitle_cues": cues });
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

/// Quatre secondes de la fixture sur V1, et les sous-titres `srt` en
/// français, incrustés.
fn captioned(agent: &mut Agent, dir: &std::path::Path) -> Outcome<()> {
    agent.project(dir)?;
    let media_id = agent.import(&fixture(FIXTURE, dir)?)?;
    let track = json!({ "op": "add_track", "kind": "video", "name": "V1" });
    let added = agent.done("timeline_edit", &track)?;
    let video = added["created_track_ids"][0]
        .as_str()
        .ok_or("piste absente")?;
    let source = json!({ "media_id": media_id, "start": "0/1", "duration": "4/1" });
    let insert = json!({ "op": "insert", "track_id": video, "at": "0/1", "source": source });
    agent.done("timeline_edit", &insert)?;
    attach(agent, SRT)
}

/// `srt` attachés en français, incrustés.
fn attach(agent: &mut Agent, srt: &str) -> Outcome<()> {
    let style = json!({ "font": "Liberation Sans", "size": 64, "margin": 60 });
    let attach = json!({ "language": "fr", "mode": "burn_in", "style": style, "srt": srt });
    agent.done("subtitles_set", &attach)?;
    Ok(())
}

/// Les fichiers des morceaux de `answer`.
fn pieces(answer: &Value) -> Outcome<Vec<String>> {
    let pieces = answer["pieces"].as_array().ok_or("pas de morceaux")?;
    let files = pieces.iter().map(|piece| piece["file"].to_string());
    Ok(files.collect())
}

/// Le temps de la correction `srt` à son affichage : la lecture prête
/// quand le serveur incruste la réplique `cues`, la relecture seule quand
/// la fenêtre la dessine.
fn corrected(agent: &mut Agent, srt: &str, cues: &[usize]) -> Outcome<Duration> {
    let started = Instant::now();
    attach(agent, srt)?;
    if cues.is_empty() {
        agent.done("subtitles_get", &json!({ "language": "fr" }))?;
    } else {
        ready(agent, cues)?;
    }
    Ok(started.elapsed())
}

/// LE CRITÈRE côté serveur : la réplique laissée au serveur entre dans
/// le seul morceau qu'elle touche, la réponse la nomme ; une réplique que
/// la fenêtre dessine, corrigée, ne rend rien.
///
/// Mutations qu'elle tue : l'empreinte des répliques mêlée à tous les
/// morceaux, ou à aucun (`tools/preview/play/take.rs`).
#[test]
// Les deux temps se disent au journal de test : la PR les rapporte.
#[allow(clippy::print_stderr)]
fn a_cue_the_window_cannot_draw_is_burnt_into_its_piece_only() -> TestResult {
    let Some(_machine) = machine("preview_play_captions")? else {
        return Ok(());
    };
    let dir = test_dir("lecture-sous-titres")?;
    let mut agent = Agent::start(&dir)?;
    captioned(&mut agent, &dir)?;
    let drawn = pieces(&ready(&mut agent, &[])?)?;
    let served = ready(&mut agent, &[1])?;
    assert_eq!(
        served["subtitles"],
        json!({ "language": "fr", "cues": [1] })
    );
    let burnt = pieces(&served)?;
    assert_eq!(burnt.len(), 2);
    assert_eq!(
        burnt[0], drawn[0],
        "la première réplique ne touche pas le second"
    );
    assert_ne!(burnt[1], drawn[1], "le second morceau porte la réplique");
    let fixed = SRT.replace("Bonjour", "Bonsoir");
    let before = renders(&mut agent)?;
    let answered = corrected(&mut agent, &fixed, &[])?;
    assert_eq!(pieces(&ready(&mut agent, &[1])?)?, burnt);
    assert_eq!(
        renders(&mut agent)?,
        before,
        "rien rendu pour la réplique dessinée"
    );
    let rendered = corrected(&mut agent, &fixed.replace("demain", "bientôt"), &[1])?;
    eprintln!(
        "SV-479 : réplique corrigée → affichage : incrustée par le serveur {} ms, \
         dessinée par la fenêtre {} ms",
        rendered.as_millis(),
        answered.as_millis()
    );
    agent.end()?;
    let _ = fs::remove_dir_all(&dir);
    Ok(())
}
