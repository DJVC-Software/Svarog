//! Les deux outils de bout en bout, par une session : `media_analyze {
//! op: "words" }` sur un média et sur une piste, `subtitles_set { words:
//! { from_track } }`, et leurs refus.

use super::*;

/// La voix importée et posée deux fois sur « Voix » : sa source [0 ; 2 s)
/// à 10 s, puis [2,4 s ; 4 s) à 20 s. `None` sans ffmpeg.
async fn two_clips(
    session: &mut Session,
    workspace: &Workspace,
) -> Result<Option<()>, Box<dyn StdError>> {
    let Some(media) = voice(workspace.path())? else {
        return Ok(None);
    };
    let path = media.to_string_lossy();
    let first = json!({ "path": path, "start": "0", "duration": "2" });
    let second = json!({ "path": path, "start": "2.4", "duration": "1.6" });
    let lot = json!({ "op": "batch", "ops": [
        { "op": "overwrite", "track": "Voix", "at": "10", "source": first },
        { "op": "overwrite", "track": "Voix", "at": "20", "source": second },
    ]});
    answer(&session.call("timeline_edit", lot).await?)?;
    Ok(Some(()))
}

/// Les mots de la piste « Voix », avec `extra` en plus.
async fn track_words(session: &mut Session, extra: Value) -> Result<Value, Box<dyn StdError>> {
    let mut params = json!({ "op": "words", "track": "Voix" });
    for (key, value) in extra.as_object().into_iter().flatten() {
        params[key] = value.clone();
    }
    session.call("media_analyze", params).await
}

#[tokio::test]
async fn the_words_of_a_track_are_its_clips_end_to_end_from_one_transcription() -> TestResult {
    let workspace = Workspace::new()?;
    let transcriber = fixed()?;
    let mut session = opened(&workspace, Some(Arc::clone(&transcriber))).await?;
    if two_clips(&mut session, &workspace).await?.is_none() {
        return Ok(());
    }
    let found = answer(&track_words(&mut session, json!({})).await?)?;
    session.end().await?;

    assert_eq!(found["track"], json!("Voix"));
    assert_eq!(found["words"], json!(4), "{found}");
    assert_eq!(found["text"], json!(["un", "deux", "trois", "quatre"]));
    assert_eq!(found["starts"], json!(["21/2", "23/2", "201/10", "209/10"]));
    assert_eq!(found["starts_display"][2], json!("00:00:20.100"));
    assert_eq!(found["confidence"], json!([0.9, 0.9, 0.9, 0.9]));
    assert_eq!(transcriber.calls.load(Ordering::SeqCst), 1);
    Ok(())
}

#[tokio::test]
async fn a_known_text_is_aligned_and_returned_as_written() -> TestResult {
    let workspace = Workspace::new()?;
    let mut session = opened(&workspace, Some(fixed()?)).await?;
    if two_clips(&mut session, &workspace).await?.is_none() {
        return Ok(());
    }
    let text = json!({ "text": "Un, deux, trois et quatre !" });
    let found = answer(&track_words(&mut session, text).await?)?;
    session.end().await?;

    assert_eq!(
        found["text"],
        json!(["Un,", "deux,", "trois", "et", "quatre !"])
    );
    // « et » n'est pas entendu : confiance nulle, placé entre ses voisins.
    assert_eq!(found["confidence"], json!([0.9, 0.9, 0.9, 0.0, 0.9]));
    assert_eq!(found["starts"][4], json!("209/10"));
    Ok(())
}

#[tokio::test]
async fn the_words_of_a_media_are_in_media_time() -> TestResult {
    let workspace = Workspace::new()?;
    let mut session = opened(&workspace, Some(fixed()?)).await?;
    let Some(media) = voice(workspace.path())? else {
        return Ok(());
    };
    let imported = answer(
        &session
            .call("media_import", json!({ "path": media.to_string_lossy() }))
            .await?,
    )?;
    let params = json!({
        "op": "words",
        "media_id": imported["media_id"],
        "range": { "start": "1", "duration": "2" },
    });
    let found = answer(&session.call("media_analyze", params).await?)?;
    session.end().await?;

    assert_eq!(found["text"], json!(["deux", "trois"]));
    assert_eq!(found["starts"], json!(["3/2", "5/2"]));
    Ok(())
}

#[tokio::test]
async fn one_text_per_clip_must_count_the_clips() -> TestResult {
    let workspace = Workspace::new()?;
    let mut session = opened(&workspace, Some(fixed()?)).await?;
    if two_clips(&mut session, &workspace).await?.is_none() {
        return Ok(());
    }
    let refused = refusal(&track_words(&mut session, json!({ "texts": ["un deux"] })).await?)?;
    session.end().await?;

    assert_eq!(refused["code"], json!("invalid_params"));
    assert_eq!(refused["details"]["clips"], json!(2));
    Ok(())
}

#[tokio::test]
async fn a_server_built_without_whisper_says_how_to_get_one() -> TestResult {
    let workspace = Workspace::new()?;
    let mut session = opened(&workspace, None).await?;
    let refused = refusal(&track_words(&mut session, json!({})).await?)?;
    session.end().await?;

    assert_eq!(refused["code"], json!("no_transcriber"));
    assert_eq!(refused["details"]["feature"], json!("whisper"));
    assert!(
        refused["message"]
            .as_str()
            .is_some_and(|message| message.contains("just app")),
        "{refused}"
    );
    Ok(())
}

#[tokio::test]
async fn subtitles_from_a_track_are_one_cue_per_word_in_one_call() -> TestResult {
    let workspace = Workspace::new()?;
    let mut session = opened(&workspace, Some(fixed()?)).await?;
    if two_clips(&mut session, &workspace).await?.is_none() {
        return Ok(());
    }
    let params = json!({
        "language": "fr",
        "mode": "sidecar",
        "words": { "from_track": "Voix" },
    });
    answer(&session.call("subtitles_set", params).await?)?;
    let read = answer(
        &session
            .call("subtitles_get", json!({ "language": "fr" }))
            .await?,
    )?;
    session.end().await?;

    let srt = read["srt"].as_str().ok_or("srt absent")?;
    assert!(
        srt.starts_with("1\n00:00:10,500 --> 00:00:10,900\nun\n\n2\n"),
        "{srt}"
    );
    assert!(
        srt.contains("4\n00:00:20,900 --> 00:00:21,400\nquatre\n"),
        "{srt}"
    );
    Ok(())
}
