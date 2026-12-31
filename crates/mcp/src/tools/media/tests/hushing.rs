//! `media_analyze`, op `silences` (SV-429) : une voix de test — un son
//! coupé de deux pauses, 1,5 s puis 1 s — générée par `lavfi` dans le
//! dossier de travail ; la durée minimale qui écarte la plus courte, la
//! plage qui rogne, et le seuil refusé avant tout processus.

use super::*;

/// Un la à 440 Hz sur [0, 1), [2,5, 3,5) et [4,5, 5), muet ailleurs, en
/// WAV sous `dir`.
fn paused(dir: &Path) -> Result<Option<PathBuf>, Box<dyn StdError>> {
    if !ffmpeg_installed() {
        return Ok(None);
    }
    let output = dir.join("voix.wav");
    let source = "aevalsrc=exprs='0.5*sin(2*PI*440*t)*(lt(t\\,1)+between(t\\,2.5\\,3.5)\
                  +gte(t\\,4.5))':s=48000:d=5";
    let status = process::Command::new("ffmpeg")
        .args(["-v", "error", "-y", "-f", "lavfi", "-i", source])
        .arg(&output)
        .status()?;
    if !status.success() {
        return Err(format!("ffmpeg a refusé la voix : {status}").into());
    }
    Ok(Some(output))
}

/// La réponse de l'op `silences` sur la voix, avec `extra` en plus de
/// l'op et du média ; `None` sur un poste sans ffmpeg.
async fn hushed(extra: Value) -> Result<Option<Value>, Box<dyn StdError>> {
    let workspace = Workspace::new()?;
    let Some(media) = paused(workspace.path())? else {
        return Ok(None);
    };
    let mut session = opened(&workspace).await?;
    let id = imported_id(&import(&mut session, &media).await?)?;
    let mut params = json!({ "op": "silences", "media_id": id });
    for (key, value) in extra.as_object().into_iter().flatten() {
        params[key] = value.clone();
    }
    let result = session.call("media_analyze", params).await?;
    session.end().await?;
    Ok(Some(success(&result)?.clone()))
}

/// Les instants affichés de `column`, au dixième de seconde : silencedetect
/// les place à quelques millièmes de la coupure du son.
fn tenths(answer: &Value, column: &str) -> Vec<String> {
    let shown = answer[format!("{column}_display")].as_array();
    shown
        .into_iter()
        .flatten()
        .filter_map(Value::as_str)
        .map(|at| at.chars().take(10).collect())
        .collect()
}

#[tokio::test]
async fn two_pauses_in_a_voice_give_two_silences() -> TestResult {
    let Some(answer) = hushed(json!({})).await? else {
        return Ok(());
    };
    assert_eq!(
        tenths(&answer, "starts"),
        ["00:00:01.0", "00:00:03.5"],
        "{answer}"
    );
    assert_eq!(
        tenths(&answer, "ends"),
        ["00:00:02.5", "00:00:04.5"],
        "{answer}"
    );
    assert!(
        answer["starts"][0]
            .as_str()
            .is_some_and(|at| at.contains('/')),
        "{answer}"
    );
    Ok(())
}

#[tokio::test]
async fn a_longer_minimum_drops_the_shorter_pause() -> TestResult {
    let Some(answer) = hushed(json!({ "min_duration": "1.2" })).await? else {
        return Ok(());
    };
    assert_eq!(tenths(&answer, "starts"), ["00:00:01.0"], "{answer}");
    Ok(())
}

#[tokio::test]
async fn a_range_clips_the_silences_to_its_bounds() -> TestResult {
    let range = json!({ "start": "2/1", "duration": "2/1" });
    let Some(answer) = hushed(json!({ "range": range })).await? else {
        return Ok(());
    };
    assert_eq!(
        tenths(&answer, "starts"),
        ["00:00:02.0", "00:00:03.5"],
        "{answer}"
    );
    assert_eq!(answer["ends_display"][1], json!("00:00:04.000"), "{answer}");
    Ok(())
}

#[tokio::test]
async fn a_zero_minimum_is_refused_before_any_process() -> TestResult {
    let workspace = Workspace::new()?;
    let mut session = opened(&workspace).await?;
    let params = json!({ "op": "silences", "media_id": "1", "min_duration": "0/1" });
    let result = session.call("media_analyze", params).await?;
    session.end().await?;
    let refused = refusal(&result)?;
    assert_eq!(refused["code"], json!("invalid_params"), "{result}");
    assert_eq!(refused["details"]["parameter"], json!("min_duration"));
    Ok(())
}
