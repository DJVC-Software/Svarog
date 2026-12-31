//! La couverture de l'export (SV-488) : l'instant exact, le titre et son
//! modèle partent dans `render_start`, et le fichier que la réponse nomme
//! revient à l'export ; sans titre, l'image seule est demandée.

use serde_json::{Value, json};
use svarog_timeline::{TextPreset, Timecode};

use super::bench::{Bench, TestResult, like_main, outcome};
use super::exporting::{RENDER, order, tools};
use super::stub::Reply;
use crate::domain::{Call, CoverOrder, Delivery, Exported, Launched, RenderId};

/// Le fichier que la réponse de l'épreuve nomme.
const COVER: &str = "/rendus/export.cover.png";

/// `render_start` met le rendu en file et nomme sa couverture.
fn covering(method: &str, params: &Value) -> Reply {
    match (method, params["name"].as_str()) {
        ("tools/list", _) => tools(),
        (_, Some("render_start")) => outcome(
            &json!({ "render_id": RENDER, "cover": { "output": COVER, "at": "1/1",
                "width": 1080, "height": 1920 } }),
            false,
        ),
        _ => like_main(method, params),
    }
}

#[test]
fn the_cover_leaves_with_render_start_and_its_file_comes_back() -> TestResult {
    let mut bench = Bench::ready(covering)?;
    let mut order = order("tiktok")?;
    order.cover = Some(CoverOrder {
        at: Timecode::new(1, 3)?,
        title: "Trois astuces".to_owned(),
        preset: TextPreset::Badge,
    });
    let started = bench.ask(Call::Export(order.clone()))?;
    let launched = Launched {
        warnings: Vec::new(),
        stems: Vec::new(),
        cover: Some(COVER.to_owned()),
    };
    let id = RenderId(RENDER.to_owned());
    assert_eq!(
        started,
        Delivery::Exported(Ok(Exported::Started(id, launched)))
    );
    let arguments = json!({
        "output": order.output.as_str(),
        "preset": "tiktok",
        "cover": { "at": "1/3", "title": "Trois astuces", "preset": "badge" },
    });
    assert_eq!(bench.arguments("render_start"), [arguments]);
    Ok(())
}

#[test]
fn a_cover_without_a_title_asks_for_the_image_alone() -> TestResult {
    let mut bench = Bench::ready(covering)?;
    let mut order = order("tiktok")?;
    order.cover = Some(CoverOrder {
        at: Timecode::new(2, 1)?,
        title: "  ".to_owned(),
        preset: TextPreset::Neon,
    });
    bench.ask(Call::Export(order.clone()))?;
    let sent = bench.arguments("render_start");
    assert_eq!(sent[0]["cover"], json!({ "at": "2/1" }));
    Ok(())
}
