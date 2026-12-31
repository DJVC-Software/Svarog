//! `snap: "frame"` (SV-474) par le protocole, sans média : une coupe, un
//! marqueur et un calque posés entre deux trames, arrondis à la plus
//! proche, et la réponse qui dit l'écart le plus grand. Sans `snap`, le
//! refus `off_frame` reste.

use serde_json::{Value, json};

use crate::testing::{self, Session, TestResult, Workspace, with_a_bare_cut};

use super::super::EDIT;

/// Une session sur la coupe nue de `with_a_bare_cut`, à 25 i/s.
async fn on_a_cut(workspace: &Workspace) -> Result<Session, Box<dyn std::error::Error>> {
    let path = workspace.path().join("coupe.svarog");
    with_a_bare_cut(&path)?;
    let mut session = Session::serve(testing::server(workspace.path())?);
    let opened = session
        .call("project_open", json!({ "path": path.to_string_lossy() }))
        .await?;
    assert_ne!(opened["isError"], json!(true), "{opened}");
    Ok(session)
}

/// Le contenu structuré d'un résultat, refus ou succès.
fn structured(result: &Value) -> &Value {
    &result["structuredContent"]
}

/// Une coupe à 0,51 s, entre la 12ᵉ et la 13ᵉ trame, tombe sur la 13ᵉ ;
/// la réponse dit l'écart, 0,01 s. Sans `snap`, le refus reste.
///
/// Tue : `frame` qui n'arrondirait pas, ou vers le bas ; un arrondi
/// appliqué sans être demandé.
#[tokio::test]
async fn a_cut_between_two_frames_lands_on_the_nearest_under_snap_frame() -> TestResult {
    let workspace = Workspace::new()?;
    let mut session = on_a_cut(&workspace).await?;
    let refused = session
        .call(EDIT, json!({ "op": "split", "track": "V1", "at": "0.51" }))
        .await?;
    let cut = json!({ "op": "split", "track": "V1", "at": "0.51", "snap": "frame" });
    let result = session.call(EDIT, cut).await?;
    let read = session.call("timeline_inspect", json!({})).await?;
    session.end().await?;
    let code = &structured(&refused)["details"]["source"]["code"];
    assert_eq!(code, &json!("off_frame"), "{refused}");
    let snapped = &structured(&result)["snapped"];
    assert_eq!(
        snapped,
        &json!([{ "to": "frame", "max_offset": "0.01" }]),
        "{result}"
    );
    assert_eq!(
        structured(&read)["clips"][1]["position"],
        json!("13/25"),
        "{read}"
    );
    Ok(())
}

/// Dans un lot, chaque opération arrondie dit son rang ; un marqueur se
/// pose aussi sur la trame.
///
/// Tue : le rang perdu ; `set_marker` qui ignorerait `snap`.
#[tokio::test]
async fn a_marker_snapped_to_the_frame_in_a_batch_says_its_rank() -> TestResult {
    let workspace = Workspace::new()?;
    let mut session = on_a_cut(&workspace).await?;
    let ops = json!([
        { "op": "split", "track": "V1", "at": "1", "snap": "frame" },
        { "op": "set_marker", "at": "1.27", "label": "Pic", "color": "red", "snap": "frame" },
    ]);
    let result = session
        .call(EDIT, json!({ "op": "batch", "ops": ops }))
        .await?;
    let read = session.call("timeline_inspect", json!({})).await?;
    session.end().await?;
    let snapped = &structured(&result)["snapped"];
    let wanted = json!([
        { "to": "frame", "max_offset": "0", "index": 0 },
        { "to": "frame", "max_offset": "0.01", "index": 1 },
    ]);
    assert_eq!(snapped, &wanted, "{result}");
    assert_eq!(
        structured(&read)["markers"][0]["at"],
        json!("32/25"),
        "{read}"
    );
    Ok(())
}

/// Un calque posé entre les trames : son début et sa durée arrondis, et
/// l'écart le plus grand des deux rendu.
///
/// Tue : la durée gardée hors trame (le domaine la refuserait) ; l'écart
/// du début rendu au lieu du plus grand.
#[tokio::test]
async fn a_text_layer_snapped_to_the_frame_rounds_its_start_and_duration() -> TestResult {
    let workspace = Workspace::new()?;
    let mut session = on_a_cut(&workspace).await?;
    let track = json!({ "op": "add_track", "kind": "text", "name": "Titres" });
    let added = session.call(EDIT, track).await?;
    assert_ne!(added["isError"], json!(true), "{added}");
    let create = json!({ "op": "create", "track": "Titres", "content": "UN",
        "range": { "start": "0.51", "duration": "1.015" }, "snap": "frame",
        "style": { "font_family": "DejaVu Sans", "size_px": 48, "color": "#ffffffff",
                   "align": "center" } });
    let result = session.call("text_layer_edit", create).await?;
    let read = session.call("timeline_inspect", json!({})).await?;
    session.end().await?;
    let snapped = &structured(&result)["snapped"];
    assert_eq!(
        snapped,
        &json!([{ "to": "frame", "max_offset": "0.015" }]),
        "{result}"
    );
    let layer = &structured(&read)["layers"][0]["range"];
    assert_eq!(layer["start"], json!("13/25"), "{read}");
    assert_eq!(layer["duration"], json!("1/1"), "{read}");
    Ok(())
}
