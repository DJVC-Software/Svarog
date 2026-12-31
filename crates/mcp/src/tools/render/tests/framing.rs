//! Les préréglages des réseaux (SV-445) devant un projet d'un autre
//! cadre : refusés par `frame_mismatch`, qui nomme les deux cadres, ou
//! acceptés avec `letterbox`.

use std::sync::Arc;

use serde_json::json;
use svarog_render::OutputPreset;

use crate::testing::{TestResult, Workspace};

use super::{Outcome, START, Script, bench, finished, launched, refusal, scripted, success, until};

/// Le projet du banc est en 1920 × 1080 : chaque préréglage vertical le
/// refuse, et le refus dit de combien recadrer.
#[tokio::test]
async fn a_vertical_preset_refuses_a_landscape_project_and_names_both_frames() -> TestResult {
    let workspace = Workspace::new()?;
    let script = Arc::new(Script::default());
    let mut session = bench(
        &workspace,
        scripted(&script, Vec::new(), Outcome::Done(finished()?)),
    )
    .await?;
    let output = workspace.path().join("vertical.mp4");
    for preset in ["tiktok", "reels", "shorts"] {
        let refused = session
            .call(
                START,
                json!({ "output": output.to_string_lossy(), "preset": preset }),
            )
            .await?;
        let refused = refusal(&refused)?;
        assert_eq!(
            refused["code"],
            json!("frame_mismatch"),
            "{preset} {refused}"
        );
        assert_eq!(
            refused["details"],
            json!({ "frame_width": 1080, "frame_height": 1920, "width": 1920, "height": 1080 }),
            "{preset}"
        );
    }
    session.end().await?;
    Ok(())
}

/// Avec `letterbox`, le même projet part en file sous le préréglage
/// demandé, et la réponse ne porte aucun avertissement de limite : le
/// banc dure moins que toute limite. Elle propose le master des réseaux
/// (SV-475), que le projet du banc n'a pas.
#[tokio::test]
async fn letterbox_turns_the_refusal_into_a_render_of_the_asked_preset() -> TestResult {
    let workspace = Workspace::new()?;
    let script = Arc::new(Script::default());
    let mut session = bench(
        &workspace,
        scripted(&script, Vec::new(), Outcome::Done(finished()?)),
    )
    .await?;
    script.release(1);
    let output = workspace.path().join("carre.mp4");
    let asked = json!({
        "output": output.to_string_lossy(),
        "preset": "square_1080",
        "letterbox": true,
    });
    let started = session.call(START, asked).await?;
    let started = success(&started)?;
    let warnings = started["warnings"].as_array().cloned().unwrap_or_default();
    assert_eq!(warnings.len(), 1, "{started}");
    assert_eq!(warnings[0]["code"], json!("no_master"));
    assert_eq!(
        warnings[0]["proposed"],
        json!({ "lufs": -14.0, "true_peak": -1.0 })
    );
    let id = started["render_id"].as_str().ok_or("render_id absent")?;
    assert_eq!(launched(&script, 0).await?.preset, OutputPreset::Square1080);
    until(&mut session, id, "done").await?;
    session.end().await?;
    Ok(())
}
