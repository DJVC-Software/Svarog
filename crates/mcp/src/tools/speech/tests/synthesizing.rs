//! `speech_synthesize` qui aboutit : ce qu'il rend, où le fichier va, et
//! la voix posée sur la timeline — le critère du ticket.

use std::fs;

use super::*;

/// Une phrase dite est rangée sous `voix/` à côté du projet, importée, et
/// décrite : son média, sa durée sous ses deux formes, ce que le moteur a
/// facturé, et son chemin depuis la racine.
#[tokio::test]
async fn a_said_phrase_is_shelved_beside_the_project_and_imported() -> TestResult {
    if !ffprobe_present()? {
        return Ok(());
    }
    let workspace = Workspace::new()?;
    let fake = fake(&workspace)?;
    let mut session = opened(&workspace, &fake).await?;
    let result = synthesize(&mut session, "Dobar dan", SERBIAN, None).await?;
    let said = success(&result)?.clone();
    let listed = success(&session.call("media_list", json!({})).await?)?.clone();
    session.end().await?;

    assert!(said["media_id"].is_string(), "{said}");
    // 24 000 échantillons à 48 kHz : une demi-seconde, comptée à la main.
    assert_eq!(said["duration_display"], json!("00:00:00.500"), "{said}");
    // « Dobar dan » : neuf caractères, espace compris.
    assert_eq!(
        said["cost"],
        json!({ "units": 9, "unit": "characters" }),
        "{said}"
    );
    assert_eq!(said["reused"], json!(false), "{said}");
    assert_eq!(fake.synthesized(), 1);
    shelved_under_voix(&workspace, &said)?;

    let media = listed["media"].as_array().ok_or("liste absente")?;
    assert_eq!(media.len(), 1, "{listed}");
    assert_eq!(media[0]["id"], said["media_id"], "{listed}");
    assert_eq!(media[0]["duration"], said["duration"], "{listed}");
    Ok(())
}

/// Le fichier que `path` nomme est sous `voix/` à la racine du test, un
/// WAV — ce que le faux rend —, et le cache où il a été rendu est vide.
fn shelved_under_voix(workspace: &Workspace, said: &Value) -> TestResult {
    let path = said["path"].as_str().ok_or("path absent")?;
    let (dir, name) = path.split_once('/').ok_or("path sans dossier")?;
    assert_eq!(dir, "voix", "{said}");
    let shelved = workspace.path().join("voix").join(name);
    assert_eq!(
        shelved.extension().and_then(|ext| ext.to_str()),
        Some("wav"),
        "{said}"
    );
    assert!(shelved.is_file(), "{said}");
    assert_eq!(
        files(&testing::synth_dir(workspace.path()))?,
        Vec::<String>::new(),
        "le rendu a quitté le cache"
    );
    Ok(())
}

/// Aucun chemin absolu ne sort : ni le répertoire du test, qui est la
/// racine, ni le cache où le moteur a rendu.
#[tokio::test]
async fn the_answer_names_neither_the_root_nor_the_cache() -> TestResult {
    if !ffprobe_present()? {
        return Ok(());
    }
    let workspace = Workspace::new()?;
    let fake = fake(&workspace)?;
    let mut session = opened(&workspace, &fake).await?;
    let result = synthesize(&mut session, "Dobar dan", SERBIAN, None).await?;
    success(&result)?;
    session.end().await?;

    // Le nom du répertoire du test est unique au processus et au test : un
    // jeton qu'aucune autre partie de la réponse ne peut porter.
    let token = workspace
        .path()
        .file_name()
        .ok_or("répertoire sans nom")?
        .to_string_lossy()
        .into_owned();
    let whole = result.to_string();
    assert!(!whole.contains(&token), "{whole}");
    Ok(())
}

/// Le critère du ticket, sans `audio_edit` (SV-146), qui n'existe pas : la
/// voix se pose par `timeline_edit insert` sur une piste `audio`, son
/// `media_id` recopié de la réponse.
///
/// Sa `duration`, une demi-seconde, tombe entre deux trames à 25 i/s :
/// recopiée telle quelle, elle est refusée par `off_frame` (SV-266), dont
/// le message nomme la trame précédente, 12/25 s, comptée à la main ;
/// ramenée à elle, comme la description de l'outil le dit, la voix se
/// pose. Le refus n'écrit rien : un seul clip ensuite.
#[tokio::test]
async fn a_said_phrase_is_laid_on_an_audio_track_by_timeline_edit() -> TestResult {
    if !ffprobe_present()? {
        return Ok(());
    }
    let workspace = Workspace::new()?;
    let fake = fake(&workspace)?;
    let mut session = opened(&workspace, &fake).await?;
    let said = success(&synthesize(&mut session, "Dobar dan", SERBIAN, None).await?)?.clone();
    let track = json!({ "op": "add_track", "kind": "audio", "name": "Voix" });
    let added = success(&session.call("timeline_edit", track).await?)?.clone();
    let track = &added["created_track_ids"][0];
    let copied = lay(&mut session, track, &said, &said["duration"]).await?;
    let laid = lay(&mut session, track, &said, &json!("12/25")).await?;
    let read = success(&session.call("timeline_inspect", json!({})).await?)?.clone();
    session.end().await?;

    let off = &refusal(&copied)?["details"]["source"];
    assert_eq!(off["code"], json!("off_frame"), "{copied}");
    let named = off["message"].as_str().unwrap_or_default();
    assert!(named.contains("trame précédente 12/25 s"), "{copied}");
    success(&laid)?;
    let clips = read["clips"].as_array().ok_or("clips absents")?;
    assert_eq!(clips.len(), 1, "{read}");
    assert_eq!(clips[0]["media_id"], said["media_id"], "{read}");
    assert_eq!(
        clips[0]["duration_display"],
        json!("00:00:00.480"),
        "{read}"
    );
    Ok(())
}

/// Ce que `timeline_edit insert` répond à la voix `said` posée à 0 sur
/// `track`, sur `duration` de sa source.
async fn lay(
    session: &mut Session,
    track: &Value,
    said: &Value,
    duration: &Value,
) -> Result<Value, Box<dyn StdError>> {
    let insert = json!({
        "op": "insert",
        "track_id": track,
        "at": "0/1",
        "source": { "media_id": said["media_id"], "start": "0/1", "duration": duration },
    });
    session.call("timeline_edit", insert).await
}

/// La voix voyage avec le projet : le fichier sauvegardé la nomme par un
/// chemin relatif à son répertoire, pas par le chemin absolu du poste.
#[tokio::test]
async fn the_saved_project_names_the_voice_relative_to_itself() -> TestResult {
    if !ffprobe_present()? {
        return Ok(());
    }
    let workspace = Workspace::new()?;
    let fake = fake(&workspace)?;
    let mut session = opened(&workspace, &fake).await?;
    let said = success(&synthesize(&mut session, "Dobar dan", SERBIAN, None).await?)?.clone();
    success(&session.call("project_save", json!({})).await?)?;
    session.end().await?;

    let written = fs::read_to_string(project(&workspace))?;
    let path = said["path"].as_str().ok_or("path absent")?;
    assert!(written.contains(&format!("\"{path}\"")), "{written}");
    let root = workspace.path().to_string_lossy().replace('\\', "\\\\");
    assert!(!written.contains(&root), "{written}");
    Ok(())
}
