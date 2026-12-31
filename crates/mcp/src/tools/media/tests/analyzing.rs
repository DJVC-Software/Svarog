//! `media_analyze`, op `waveform` (SV-395) : les pics d'un vrai son, le
//! refus d'un média muet, et la borne des seaux.

use super::*;

/// La colonne `name` des pics d'une réponse.
fn column<'a>(answer: &'a Value, name: &str) -> Result<&'a Vec<Value>, Box<dyn StdError>> {
    answer["peaks"][name]
        .as_array()
        .ok_or_else(|| format!("colonne {name} absente : {answer}").into())
}

#[tokio::test]
async fn the_waveform_of_a_sine_has_its_peaks_in_three_columns() -> TestResult {
    let Some(media) = fixture("sine-440-10s.wav")? else {
        return Ok(());
    };
    let workspace = Workspace::new()?;
    let mut session = opened(&workspace).await?;
    let id = imported_id(&import(&mut session, &media).await?)?;
    let params = json!({ "op": "waveform", "media_id": id, "buckets": 40 });
    let result = session.call("media_analyze", params).await?;
    session.end().await?;
    let answer = success(&result)?;
    assert_eq!(answer["buckets"], json!(40), "{answer}");
    let max = column(answer, "max")?;
    assert_eq!(max.len(), 40);
    assert_eq!(column(answer, "min")?.len(), 40);
    // `sine` de lavfi : un huitième de la pleine échelle, au millième.
    assert!(
        max.iter().all(|peak| peak.as_f64() == Some(0.125)),
        "{max:?}"
    );
    Ok(())
}

#[tokio::test]
async fn a_media_without_sound_is_refused_as_unsupported() -> TestResult {
    let Some(media) = fixture("testsrc-720p-noaudio-5s.mp4")? else {
        return Ok(());
    };
    let workspace = Workspace::new()?;
    let mut session = opened(&workspace).await?;
    let id = imported_id(&import(&mut session, &media).await?)?;
    let params = json!({ "op": "waveform", "media_id": id });
    let result = session.call("media_analyze", params).await?;
    session.end().await?;
    assert_eq!(refusal(&result)?["code"], json!("unsupported"), "{result}");
    Ok(())
}

#[tokio::test]
async fn more_buckets_than_the_ceiling_are_refused_before_any_media() -> TestResult {
    let workspace = Workspace::new()?;
    let mut session = session(&workspace)?;
    let params = json!({ "op": "waveform", "media_id": "1", "buckets": 2001 });
    let result = session.call("media_analyze", params).await?;
    session.end().await?;
    let refused = refusal(&result)?;
    assert_eq!(refused["code"], json!("invalid_limit"), "{result}");
    assert_eq!(refused["details"]["parameter"], json!("buckets"));
    Ok(())
}

#[tokio::test]
async fn the_loudness_of_a_sine_follows_its_amplitude() -> TestResult {
    let Some(media) = fixture("sine-440-10s.wav")? else {
        return Ok(());
    };
    let workspace = Workspace::new()?;
    let mut session = opened(&workspace).await?;
    let id = imported_id(&import(&mut session, &media).await?)?;
    let range = json!({ "start": "1/1", "duration": "2/1" });
    let params = json!({ "op": "loudness", "media_id": id, "range": range });
    let result = session.call("media_analyze", params).await?;
    session.end().await?;
    let answer = success(&result)?;
    // Un sinus mono d'un huitième de la pleine échelle : carré moyen
    // 1/128, soit −0,691 + 10·log10(1/128) ≈ −21,8 LUFS (BS.1770, la
    // pondération K à 440 Hz près) ; crête 20·log10(1/8) ≈ −18,1 dBFS.
    let lufs = answer["integrated_lufs"].as_f64().ok_or("sans sonie")?;
    let expected = -0.691 + 10.0 * (1.0_f64 / 128.0).log10();
    assert!((lufs - expected).abs() < 0.5, "{answer}");
    let peak = answer["peak_dbfs"].as_f64().ok_or("sans crête")?;
    assert!((peak - 20.0 * (0.125_f64).log10()).abs() < 0.2, "{answer}");
    Ok(())
}
