//! Le catalogue que la ressource du projet porte (SV-156) : les lignes de
//! `media_list`, toutes, sans page.

use super::*;

/// La ressource du projet nomme un média importé par son identifiant et
/// par le nom de son fichier, jamais par le répertoire qui le contient —
/// sous aucune forme, celle d'une chaîne JSON comprise.
///
/// Tue, mutations jouées : le catalogue vide ; une ligne qui porte le
/// chemin du média.
#[tokio::test]
async fn the_project_resource_names_a_medium_by_its_file_never_by_its_directory() -> TestResult {
    let Some(media) = fixture("sine-440-10s.wav")? else {
        return Ok(());
    };
    let workspace = Workspace::new()?;
    let mut session = opened(&workspace).await?;
    let id = imported_id(&import(&mut session, &media).await?)?;
    let read = session.resource("svarog://project/current").await?;
    session.end().await?;
    let text = read["contents"][0]["text"]
        .as_str()
        .ok_or_else(|| format!("contenu sans texte : {read}"))?;
    let state: Value = serde_json::from_str(text)?;
    let lines = state["media"]
        .as_array()
        .ok_or_else(|| format!("catalogue absent : {state}"))?;
    let [line] = lines.as_slice() else {
        return Err(format!("un seul média attendu : {state}").into());
    };
    assert_eq!(line["id"], json!(id), "{line}");
    assert_eq!(line["file_name"], "sine-440-10s.wav", "{line}");
    let directory = media.parent().ok_or("fixture sans répertoire")?;
    let written = serde_json::to_string(&directory.to_string_lossy())?;
    let escaped = written.trim_matches('"');
    assert!(!text.contains(escaped), "{escaped} dans {text}");
    Ok(())
}
