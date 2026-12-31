//! Le moniteur sur l'écran large (SV-357), contre le bouchon : l'image que
//! `preview` rend, décodée et montrée ; la tête de lecture menée au clavier,
//! une trame à la fois ; et rien de demandé sur un écran étroit.
//!
//! Le projet est celui de la vidéo de test (`bench::TEST_100`), à 24 i/s.

use base64::Engine;
use base64::engine::general_purpose::STANDARD;
use egui::Key;
use egui::accesskit::Role;
use egui_kittest::kittest::Queryable;
use image_webp::{ColorType, WebPEncoder};
use serde_json::{Value, json};

use super::mouse::quiet;
use super::{Mode, Shown, TestResult};
use crate::client::tests::bench::like_main;
use crate::client::tests::stub::Reply;
use crate::domain::{Phase, Shot};
use crate::window::monitor::{BACK, END, FORWARD, START};

/// L'image que le bouchon rend : trois pixels sur deux, chacun d'une
/// couleur, que le moniteur doit retrouver à l'octet près.
const PIXELS: [u8; 24] = [
    255, 0, 0, 255, 0, 255, 0, 255, 0, 0, 255, 255, //
    255, 255, 0, 255, 0, 255, 255, 255, 255, 0, 255, 255,
];

/// `preview` comme `svarog-mcp` le rend : sa réponse, et l'image en WebP
/// sans perte dans un bloc image ; le reste comme `main`.
fn rendering(method: &str, params: &Value) -> Reply {
    if params["name"] != "preview" {
        return like_main(method, params);
    }
    let mut webp = Vec::new();
    let encoded = WebPEncoder::new(&mut webp).encode(&PIXELS, 3, 2, ColorType::Rgba8);
    if encoded.is_err() {
        return Reply::Error;
    }
    let at = params["arguments"]["at"].clone();
    let report = json!({ "media_id": null, "at": at, "width": 3, "height": 2,
                         "format": "webp", "quality": null, "read": "source" });
    Reply::Result(json!({
        "content": [
            { "type": "text", "text": report.to_string() },
            { "type": "image", "data": STANDARD.encode(&webp), "mimeType": "image/webp" },
        ],
        "structuredContent": report,
        "isError": false,
    }))
}

/// L'image que le moniteur de la fenêtre montre.
fn shown(shown: &Shown) -> Option<Shot> {
    let window = shown.harness.state().as_ref()?;
    let Phase::Attached(desk) = window.review().phase() else {
        return None;
    };
    desk.monitor().shot().map(|(shot, _)| shot.clone())
}

/// L'instant de chaque `preview` que le bouchon a reçu.
fn aimed(shown: &Shown) -> Vec<Value> {
    let record = shown.stub.record();
    let preview = |(_, params): &&(String, Value)| params["name"] == "preview";
    let at = |(_, params): &(String, Value)| params["arguments"]["at"].clone();
    record.requests.iter().filter(preview).map(at).collect()
}

/// Une image par réponse, jusqu'à ce que le moniteur montre une image à
/// l'instant `at`.
fn until_framed(shown: &mut Shown, at: &str) -> TestResult {
    shown.until(|shown| shown_at(shown).as_deref() == Some(at))
}

/// L'instant de l'image montrée, dans la forme du fil.
fn shown_at(shown: &Shown) -> Option<String> {
    let shot = self::shown(shown)?;
    Some(format!("{}/{}", shot.at.num(), shot.at.den()))
}

/// Le critère du décodage : le moniteur montre l'image que le serveur a
/// rendue, pixel pour pixel, à ses dimensions, sous le libellé `composé`.
///
/// Les mutations qu'elle tue, dans `client/frame.rs` : un canal perdu au
/// décodage, l'image demandée en `small`.
#[test]
fn the_monitor_shows_the_image_preview_rendered_pixel_for_pixel() -> TestResult {
    let mut shown = Shown::wide(rendering)?;
    until_framed(&mut shown, "0/1")?;
    let shot = self::shown(&shown).ok_or("aucune image")?;
    assert_eq!((shot.width, shot.height), (3, 2));
    assert_eq!(shot.rgba, PIXELS);
    assert!(shown.shows("composé"));
    let sizes = shown
        .stub
        .record()
        .requests
        .iter()
        .filter(|(_, params)| params["name"] == "preview")
        .map(|(_, params)| params["arguments"]["size"].clone())
        .collect::<Vec<_>>();
    assert_eq!(sizes, [json!("medium")]);
    Ok(())
}

/// Le critère du clavier : la flèche droite avance la tête de lecture d'une
/// trame, à la cadence lue du serveur, et en demande l'image ; la flèche
/// gauche la ramène.
///
/// Les mutations qu'elle tue, dans `window/monitor.rs` : le pas d'une
/// seconde au lieu d'une trame ; la flèche jamais lue ; l'image jamais
/// redemandée quand la tête de lecture bouge (`window.rs`).
#[test]
fn arrow_right_steps_the_playhead_one_frame_and_asks_for_its_image() -> TestResult {
    let mut shown = Shown::wide(rendering)?;
    until_framed(&mut shown, "0/1")?;
    shown.harness.key_press(Key::ArrowRight);
    until_framed(&mut shown, "1/24")?;
    shown.harness.key_press(Key::ArrowLeft);
    until_framed(&mut shown, "0/1")?;
    assert_eq!(aimed(&shown), [json!("0/1"), json!("1/24"), json!("0/1")]);
    Ok(())
}

/// Le critère de l'écran étroit : le moniteur n'y est pas, et aucune image
/// n'est demandée.
///
/// La mutation qu'elle tue, dans `window/screen.rs` : l'image visée quel
/// que soit l'écran.
#[test]
fn a_narrow_window_asks_for_no_image() -> TestResult {
    let mut shown = Shown::new(Mode::Serve, rendering)?;
    shown.until_shown("voix.wav")?;
    for _ in 0..8 {
        shown.harness.step();
    }
    assert!(quiet(&shown), "une réponse de trop");
    assert_eq!(aimed(&shown), Vec::<Value>::new());
    assert!(!shown.shows("composé"));
    Ok(())
}

/// Un clic sur le bouton du transport qui porte `label`.
fn press(shown: &mut Shown, label: &str) {
    shown
        .harness
        .get_by_role_and_label(Role::Button, label)
        .click();
    shown.harness.step();
}

/// La durée du montage montré, dans la forme du fil.
fn duration(shown: &Shown) -> Option<String> {
    let window = shown.harness.state().as_ref()?;
    let Phase::Attached(desk) = window.review().phase() else {
        return None;
    };
    let duration = desk.scene().facts().duration;
    Some(format!("{}/{}", duration.num(), duration.den()))
}

/// Le critère du transport (SV-410) : chaque bouton sous l'image mène la
/// tête de lecture où sa touche la mène, et le moniteur en demande
/// l'image : une image après, une avant, la fin, le début.
///
/// Les mutations qu'elle tue, dans `window/monitor/transport.rs` et
/// `window/asks.rs` : un bouton jamais rendu en demande ; deux boutons
/// échangés ; la tête de lecture jamais posée.
#[test]
fn the_transport_buttons_lead_the_playhead_where_their_keys_do() -> TestResult {
    let mut shown = Shown::wide(rendering)?;
    until_framed(&mut shown, "0/1")?;
    press(&mut shown, FORWARD);
    until_framed(&mut shown, "1/24")?;
    press(&mut shown, BACK);
    until_framed(&mut shown, "0/1")?;
    let end = duration(&shown).ok_or("aucune scène")?;
    assert_ne!(end, "0/1");
    press(&mut shown, END);
    until_framed(&mut shown, &end)?;
    press(&mut shown, START);
    until_framed(&mut shown, "0/1")?;
    Ok(())
}

/// Le critère de l'affiche (SV-415) : la fenêtre qu'on ferme laisse
/// l'image de son moniteur comme affiche du projet, que l'accueil relit.
///
/// La mutation qu'elle tue, dans `window.rs` : l'affiche jamais gardée à
/// la fermeture.
#[test]
fn a_closed_window_leaves_its_monitor_image_as_the_poster() -> TestResult {
    let mut shown = Shown::wide(rendering)?;
    until_framed(&mut shown, "0/1")?;
    let dir = std::env::temp_dir().join(format!("svarog-affiche-{}", std::process::id()));
    let project = crate::domain::ProjectPath::new(std::env::temp_dir().join("Affiche.svarog"))?;
    let window = shown.harness.state_mut().as_mut().ok_or("aucune fenêtre")?;
    window.keep_poster(dir.clone(), project.clone());
    let viewports = &mut shown.harness.input_mut().viewports;
    let root = viewports.entry(egui::ViewportId::ROOT).or_default();
    root.events.push(egui::ViewportEvent::Close);
    shown.harness.step();
    let poster = crate::poster::read(&dir, &project).ok_or("aucune affiche")?;
    std::fs::remove_dir_all(&dir)?;
    assert_eq!(poster.size, [3, 2]);
    assert_eq!(poster.pixels[0].to_srgba_unmultiplied(), [255, 0, 0, 255]);
    Ok(())
}
