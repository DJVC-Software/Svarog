//! L'op `frame` avec `output` (SV-448) : la trame écrite en PNG, et ce
//! qui se refuse avant elle ou en l'écrivant.
//!
//! Le moteur d'épreuve rend une trame noire de 16 × 9 quelle que soit
//! l'échelle demandée : le cadre entier du projet se mesure contre le
//! vrai moteur (`cmd/svarog-mcp/tests/preview/still.rs`).

use std::fs;
use std::io::Cursor;

use super::*;

/// Un serveur au moteur d'épreuve, sur un projet ouvert dans `workspace`.
async fn counted(workspace: &Workspace) -> Result<Session, Box<dyn StdError>> {
    let counted = Counted::new(Duration::ZERO);
    let server = testing::server_with(workspace.path(), counted.engine())?;
    let mut session = Session::serve(server.session());
    open(&mut session, workspace).await?;
    Ok(session)
}

#[tokio::test]
async fn the_frame_is_written_as_a_png_and_the_answer_names_it() -> TestResult {
    let workspace = Workspace::new()?;
    let mut session = counted(&workspace).await?;
    let output = workspace.path().join("image.png");
    let ask = json!({ "op": "frame", "at": "0/1", "output": output.to_string_lossy() });
    let result = session.call("preview", ask).await?;
    session.end().await?;
    assert_ne!(result["isError"], json!(true), "{result}");
    let answer = &result["structuredContent"];
    assert_eq!(answer["format"], json!("png"));
    assert_eq!(answer["output"], json!(output.to_string_lossy()));
    let blocks = result["content"].as_array().ok_or("content absent")?;
    assert!(
        blocks.iter().all(|block| block["type"] != json!("image")),
        "aucun bloc image : {result}"
    );
    let decoder = png::Decoder::new(Cursor::new(fs::read(&output)?));
    let info = decoder.read_info()?.info().clone();
    assert_eq!((info.width, info.height), (16, 9));
    assert_eq!(info.color_type, png::ColorType::Rgba);
    Ok(())
}

#[tokio::test]
async fn output_with_a_media_id_is_refused_by_exclusive_params() -> TestResult {
    let workspace = Workspace::new()?;
    let mut session = counted(&workspace).await?;
    let output = workspace.path().join("image.png");
    let ask = json!({
        "op": "frame", "at": "0/1", "media_id": "1", "output": output.to_string_lossy(),
    });
    let refusal = refused(&mut session, ask).await?;
    session.end().await?;
    assert_eq!(refusal["code"], json!("exclusive_params"));
    assert_eq!(refusal["details"]["parameter"], json!("media_id"));
    assert!(!output.exists(), "rien d'écrit");
    Ok(())
}

#[tokio::test]
async fn output_outside_the_roots_is_refused_by_path_outside_roots() -> TestResult {
    let workspace = Workspace::new()?;
    let mut session = counted(&workspace).await?;
    let ask = json!({ "op": "frame", "at": "0/1", "output": "/image.png" });
    let refusal = refused(&mut session, ask).await?;
    session.end().await?;
    assert_eq!(refusal["code"], json!("path_outside_roots"));
    assert_eq!(refusal["details"]["parameter"], json!("output"));
    Ok(())
}

#[tokio::test]
async fn an_output_in_a_missing_directory_is_refused_by_image_unwritable() -> TestResult {
    let workspace = Workspace::new()?;
    let mut session = counted(&workspace).await?;
    let output = workspace.path().join("absent").join("image.png");
    let ask = json!({ "op": "frame", "at": "0/1", "output": output.to_string_lossy() });
    let refusal = refused(&mut session, ask).await?;
    session.end().await?;
    assert_eq!(refusal["code"], json!("image_unwritable"), "{refusal}");
    assert_eq!(refusal["details"]["parameter"], json!("output"));
    Ok(())
}
