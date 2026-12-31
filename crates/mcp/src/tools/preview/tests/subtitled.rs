//! L'op `frame` avec `subtitle_language` (SV-455) : ce qui se refuse
//! avant le moteur. Que l'image porte les sous-titres se mesure contre le
//! vrai moteur (`cmd/svarog-mcp/tests/preview/still.rs`,
//! `render/tests/preview/captions.rs`).

use super::*;

#[tokio::test]
async fn subtitle_language_with_a_media_id_is_refused_by_exclusive_params() -> TestResult {
    let workspace = Workspace::new()?;
    let mut session = opened(&workspace).await?;
    let ask = json!({ "op": "frame", "at": "0/1", "media_id": "1", "subtitle_language": "fr" });
    let refusal = refused(&mut session, ask).await?;
    session.end().await?;
    assert_eq!(refusal["code"], json!("exclusive_params"), "{refusal}");
    assert_eq!(refusal["details"]["parameter"], json!("media_id"));
    Ok(())
}

/// Le refus de `render_start` pour la même langue, sous le même nom de
/// paramètre, avant que le moteur ne soit demandé.
#[tokio::test]
async fn a_language_the_project_does_not_attach_is_refused_by_unknown_subtitles() -> TestResult {
    let workspace = Workspace::new()?;
    let mut session = opened(&workspace).await?;
    let ask = json!({ "op": "frame", "at": "0/1", "subtitle_language": "fr" });
    let refusal = refused(&mut session, ask).await?;
    session.end().await?;
    assert_eq!(refusal["code"], json!("unknown_subtitles"), "{refusal}");
    assert_eq!(refusal["details"]["parameter"], json!("subtitle_language"));
    Ok(())
}
