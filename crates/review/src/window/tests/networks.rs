//! Les préréglages des réseaux dans le panneau d'export (SV-445) : nommés
//! en clair, la case des bandes envoyée à `render_start`, et ses
//! avertissements montrés.

use serde_json::{Value, json};

use super::export::{calls, click, file, opened, ticked};
use super::{Mode, Shown, TestResult};
use crate::client::tests::bench::outcome;
use crate::client::tests::exporting::{RENDER, exporting};
use crate::client::tests::stub::Reply;

/// L'avertissement que le bouchon rend au lancement.
const WARNED: &str = "00:04:00.000 au-delà de 00:03:00.000, la durée indicative de TikTok \
    (relevée le 2026-12-24)";

/// Le serveur qui publie `tiktok` et `youtube_1080p`, et avertit au
/// lancement ; le reste comme l'export de l'épreuve.
fn networks(method: &str, params: &Value) -> Reply {
    match (method, params["name"].as_str()) {
        ("tools/list", _) => Reply::Result(json!({ "tools": [
            { "name": "project_open", "inputSchema": { "type": "object" } },
            { "name": "render_start", "inputSchema": {
                "$defs": { "Preset": { "oneOf": [
                    { "const": "youtube_1080p", "type": "string" },
                    { "const": "tiktok", "type": "string" },
                ] } },
                "properties": { "preset": { "$ref": "#/$defs/Preset" } },
                "type": "object",
            } },
        ] })),
        (_, Some("render_start")) => outcome(
            &json!({ "render_id": RENDER,
                     "warnings": [{ "code": "network_duration", "network": "tiktok",
                                    "message": WARNED }] }),
            false,
        ),
        _ => exporting(method, params),
    }
}

/// Le réseau se lit en clair, la case des bandes part avec le lancement,
/// et l'avertissement du serveur se montre sous l'export.
///
/// Les mutations qu'elle tue, dans `window/export.rs` et
/// `client/export.rs` : le nom du schéma montré à la place du réseau, la
/// case jamais envoyée, les avertissements jamais lus.
#[test]
fn a_network_preset_is_named_sends_its_bands_and_shows_its_warning() -> TestResult {
    let mut shown = Shown::new(Mode::Serve, networks)?;
    let file = file();
    opened(&mut shown, file.to_str().ok_or("chemin hors UTF-8")?)?;
    assert!(shown.shows("YouTube · 1080p"), "{:?}", shown.harness.root());
    click(&mut shown, "TikTok · 1080 × 1920");
    click(&mut shown, "Bandes si le cadre diffère");
    click(&mut shown, "Lancer");
    ticked(&mut shown, |shown| shown.shows(WARNED))?;
    let order = json!({ "output": file.to_str(), "preset": "tiktok", "letterbox": true });
    assert_eq!(calls(&shown, "render_start"), [order]);
    Ok(())
}
