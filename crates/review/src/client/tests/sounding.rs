//! Le son de l'export (SV-484) : les pistes tues et les pistes séparées
//! partent dans `render_start`, et les fichiers que la réponse liste
//! reviennent à l'export.

use serde_json::{Value, json};

use super::bench::{Bench, TestResult, like_main, outcome};
use super::exporting::{RENDER, order, tools};
use super::stub::Reply;
use crate::domain::{Call, Delivery, Exported, Launched, RenderId, Sound, TrackId};

/// Le fichier que la réponse de l'épreuve nomme.
const STEM: &str = "/rendus/export.stem.voix.wav";

/// `render_start` met le rendu en file et liste une piste séparée.
fn stemming(method: &str, params: &Value) -> Reply {
    match (method, params["name"].as_str()) {
        ("tools/list", _) => tools(),
        (_, Some("render_start")) => outcome(
            &json!({ "render_id": RENDER, "stems": [{ "track_id": "3", "name": "Voix", "output": STEM }] }),
            false,
        ),
        _ => like_main(method, params),
    }
}

#[test]
fn the_silenced_tracks_and_the_stems_leave_with_render_start_and_come_back() -> TestResult {
    let mut bench = Bench::ready(stemming)?;
    let mut order = order("maître")?;
    order.sound = Sound {
        mute: vec![TrackId("4".to_owned())],
        stems: true,
    };
    let started = bench.ask(Call::Export(order.clone()))?;
    let launched = Launched {
        warnings: Vec::new(),
        stems: vec![STEM.to_owned()],
        cover: None,
    };
    let id = RenderId(RENDER.to_owned());
    assert_eq!(
        started,
        Delivery::Exported(Ok(Exported::Started(id, launched)))
    );
    let arguments = json!({
        "output": order.output.as_str(),
        "preset": "maître",
        "mute": ["4"],
        "stems": true,
    });
    assert_eq!(bench.arguments("render_start"), [arguments]);
    Ok(())
}
