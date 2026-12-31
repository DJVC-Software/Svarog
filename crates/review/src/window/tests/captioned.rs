//! Les sous-titres que le moniteur pose sur l'image de la lecture (SV-479,
//! `window/monitor/titles.rs`), sur la fenêtre attachée au bouchon : la
//! langue `fr`, incrustée dans une famille du poste, porte une réplique
//! longue de 0 à 10 s, corrigée une fois `subtitles_set` reçu ; la lecture
//! répond des morceaux rendus sans sous-titres.
//!
//! Le harnais ne peint aucun pixel : l'épreuve lit les formes de l'image,
//! et la texture de la réplique parmi elles, à sa taille d'écran.

use egui::Key;
use serde_json::{Value, json};
use svarog_timeline::Timecode;

use super::export::ticked;
use super::overlaid::{chosen, titles};
use super::playing::{asked, still};
use super::titles::{choose, retype};
use super::{Shown, TestResult};
use crate::client::tests::bench::{like_main, outcome};
use crate::client::tests::stub::{Reply, Seeing};
use crate::client::tests::writing::after;

/// Une réplique en écriture linéaire B, que les polices latines n'ont pas.
const FOREIGN: &str = "\u{10000}\u{10001}";

/// La réplique lue, puis corrigée.
const SAID: [&str; 2] = ["Bonjour.", "Bonjour à tous."];

/// La réponse de `subtitles_get` qui rend la réplique `text`, incrustée
/// dans la famille du poste.
fn got(text: &str) -> Reply {
    let family = chosen().1.unwrap_or_default();
    let style = json!({ "font": family, "size": 48, "margin": 40 });
    let srt = format!("1\n00:00:00,000 --> 00:00:10,000\n{text}\n");
    let read = json!({ "language": "fr", "mode": "burn_in", "style": style, "srt": srt });
    outcome(&read, false)
}

/// Le bouchon : la réplique lue, corrigée après `subtitles_set`, et la
/// lecture prête d'un coup, ses morceaux sans titres ni sous-titres.
fn captioning(method: &str, params: &Value, seen: &[(String, Value)]) -> Reply {
    let played = json!({
        "status": "ready", "duration": "20/1", "width": 2, "height": 2,
        "sources": [{ "media_id": "1", "file": "/lecture/son.wav" }],
        "pieces": [{ "file": "/lecture/a.mp4", "start": "0/1", "end": "20/1", "ready": true }],
        "texts": [],
    });
    let mut played = played;
    let served = &params["arguments"]["subtitle_cues"];
    if served.is_array() {
        played["subtitles"] = json!({ "language": "fr", "cues": served });
    }
    match params["name"].as_str() {
        Some("subtitles_get") if after(seen, "subtitles_set") => got(SAID[1]),
        Some("subtitles_get") => got(SAID[0]),
        Some("subtitles_set") => outcome(&json!({ "language": "fr", "languages": ["fr"] }), false),
        Some("preview") => outcome(&played, false),
        _ => like_main(method, params),
    }
}

/// Le bouchon de [`captioning`], dont la réplique est écrite dans des
/// glyphes qu'aucune famille d'épreuve ne porte.
fn foreign(method: &str, params: &Value, seen: &[(String, Value)]) -> Reply {
    if params["name"] == "subtitles_get" {
        return got(FOREIGN);
    }
    captioning(method, params, seen)
}

/// La fenêtre large, ses polices données, la langue lue, la réplique
/// choisie et la lecture partie de la seconde 1 ; `None` sans famille
/// d'épreuve sur le poste.
fn rolling(script: Seeing, said: &str) -> Result<Option<Shown>, Box<dyn std::error::Error>> {
    let (fonts, Some(_)) = chosen() else {
        return Ok(None);
    };
    let mut shown = Shown::wide_seeing(script)?;
    // Les polices d'abord, comme la fenêtre les reçoit au lancement : sans
    // elles, chaque réplique serait laissée au serveur.
    if let Some(window) = shown.harness.state_mut() {
        window.draw_titles(std::sync::Arc::clone(fonts));
    }
    shown.until_shown("Voix")?;
    super::subtitles::validate(&mut shown, "fr");
    shown.until_shown(said)?;
    choose(&mut shown, said)?;
    if let Some(window) = shown.harness.state_mut() {
        window.sight.playhead = Timecode::new(1, 1)?;
    }
    shown.harness.key_press(Key::Space);
    ticked(&mut shown, |shown| still(shown).is_some())?;
    Ok(Some(shown))
}

/// LE CRITÈRE 2 : pendant la lecture, la réplique est posée par le
/// moniteur ; corrigée, elle s'élargit dès la relecture des sous-titres,
/// sans qu'aucune lecture ne soit redemandée.
///
/// Les mutations qu'elle tue, dans `monitor/titles.rs` : aucun sous-titre
/// posé sur l'image de la lecture ; le plan gardé d'un texte à l'autre
/// (`overlay/caption.rs`).
#[test]
fn a_corrected_cue_shows_during_playback_without_a_render() -> TestResult {
    let Some(mut shown) = rolling(captioning, SAID[0])? else {
        return Ok(());
    };
    shown.harness.step();
    let before = titles(&shown);
    assert_eq!(before.len(), 1, "une réplique posée : {before:?}");
    let plays = asked(&shown);
    retype(&mut shown, "Texte", SAID[1])?;
    shown.harness.key_press(Key::Enter);
    shown.until(|shown| titles(shown).first() > before.first())?;
    assert_eq!(asked(&shown), plays, "aucune lecture redemandée");
    Ok(())
}

/// LE CRITÈRE 4 : une réplique dont la police n'a pas les glyphes part au
/// serveur avec la lecture, le moniteur ne la pose pas, et la barre la
/// nomme.
///
/// Les mutations qu'elle tue : les répliques indessinables jamais données
/// à la lecture (`monitor/captions.rs`) ; une réplique incrustée posée
/// aussi par le moniteur ; la barre muette (`monitor/status.rs`).
#[test]
fn a_cue_the_font_cannot_draw_is_left_to_the_server_and_named() -> TestResult {
    let Some(mut shown) = rolling(foreign, FOREIGN)? else {
        return Ok(());
    };
    shown.until_shown(
        "sous-titre rendu par le serveur : réplique 1 (glyphes absents de la police)",
    )?;
    let played = super::subtitles::arguments(&shown, "preview");
    let last = played.last().ok_or("aucune lecture")?;
    assert_eq!(last["subtitle_cues"], json!([0]));
    assert!(titles(&shown).is_empty(), "le moniteur ne la pose pas");
    Ok(())
}
