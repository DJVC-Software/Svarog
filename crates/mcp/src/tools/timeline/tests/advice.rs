//! Les conseils avant de publier par le protocole (SV-439) : `checks`
//! avec `network`, sur un projet monté par le test, une voix générée par
//! `ffmpeg -f lavfi` et rangée là où `speech_synthesize` range les siennes.

use std::fs;

use crate::testing::{self, Machine, Session, Workspace};

use super::checks::{laid, mounted, tone};
use super::*;

/// La réponse du contrôle sous `arguments`.
async fn inspected(session: &mut Session, arguments: Value) -> Result<Value, Box<dyn StdError>> {
    let result = session.call("timeline_inspect", arguments).await?;
    assert_ne!(result["isError"], json!(true), "{result}");
    Ok(result["structuredContent"].clone())
}

/// Le conseil de `code` dans `response`.
fn advised<'a>(response: &'a Value, code: &str) -> Result<&'a Value, Box<dyn StdError>> {
    let advice = response["advice"].as_array().ok_or("advice")?;
    Ok(advice
        .iter()
        .find(|tip| tip["code"] == code)
        .ok_or(format!("{code} : {response}"))?)
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn a_network_adds_every_tip_from_the_consensus_to_the_checks() -> TestResult {
    let Some(machine) = Machine::detect().await? else {
        return Ok(());
    };
    let workspace = Workspace::new()?;
    let voice = tone(machine.ffmpeg(), workspace.path(), (440, 2, 0))?;
    let server = testing::server_with(workspace.path(), machine.engine())?;
    let mut session = Session::serve(server);
    mounted(
        &mut session,
        &workspace,
        vec![laid("Voix A", "0.4", &voice, "2")],
    )
    .await?;
    let plain = inspected(&mut session, json!({ "checks": true })).await?;
    assert_eq!(plain.get("advice"), None, "{plain}");
    let aimed = json!({ "checks": true, "network": "tiktok", "keyword": "sinus" });
    let response = inspected(&mut session, aimed).await?;
    session.end().await?;
    assert_eq!(response["network"], json!("tiktok"));
    let advice = response["advice"].as_array().ok_or("advice")?;
    assert_eq!(advice.len(), 9, "{response}");
    assert!(
        advice.iter().all(|tip| tip["source"] == "consensus"),
        "{response}"
    );
    let silent = advised(&response, "silent_text")?;
    assert_eq!(silent["verdict"], json!("review"));
    assert_eq!(
        (&silent["at"], silent["clip_ids"].as_array().map(Vec::len)),
        (&json!("0.4"), Some(1))
    );
    assert_eq!(advised(&response, "duration")?["verdict"], json!("review"));
    assert_eq!(advised(&response, "keyword")?["verdict"], json!("review"));
    Ok(())
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn a_voice_from_the_voices_folder_asks_for_the_ai_label() -> TestResult {
    let Some(machine) = Machine::detect().await? else {
        return Ok(());
    };
    let workspace = Workspace::new()?;
    let voices = workspace.path().join("voix");
    fs::create_dir_all(&voices)?;
    let voice = tone(machine.ffmpeg(), &voices, (440, 2, 0))?;
    let server = testing::server_with(workspace.path(), machine.engine())?;
    let mut session = Session::serve(server);
    mounted(
        &mut session,
        &workspace,
        vec![laid("Voix A", "1", &voice, "2")],
    )
    .await?;
    let aimed = json!({ "checks": true, "network": "reels" });
    let response = inspected(&mut session, aimed).await?;
    session.end().await?;
    let label = advised(&response, "ai_label")?;
    assert_eq!(
        (&label["verdict"], &label["at"]),
        (&json!("review"), &json!("1"))
    );
    Ok(())
}

#[tokio::test]
async fn a_network_goes_with_checks_and_a_keyword_with_a_network() -> TestResult {
    let workspace = Workspace::new()?;
    let mut session = Session::serve(testing::server(workspace.path())?);
    for (arguments, code) in [
        (json!({ "network": "tiktok" }), "exclusive_params"),
        (
            json!({ "checks": true, "keyword": "café" }),
            "exclusive_params",
        ),
        (json!({ "caption": "café" }), "exclusive_params"),
        (
            json!({ "checks": true, "network": "myspace" }),
            "invalid_params",
        ),
    ] {
        let result = session.call("timeline_inspect", arguments.clone()).await?;
        assert_eq!(result["isError"], json!(true), "{arguments}");
        assert_eq!(result["structuredContent"]["code"], json!(code), "{result}");
    }
    session.end().await?;
    Ok(())
}

/// Un média dont le dossier est marqué synthétique (`plans.json`)
/// demande la déclaration IA, sans être une voix (SV-474).
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn a_media_in_a_folder_marked_synthetic_asks_for_the_ai_label() -> TestResult {
    let Some(machine) = Machine::detect().await? else {
        return Ok(());
    };
    let workspace = Workspace::new()?;
    let plans = workspace.path().join("plans");
    fs::create_dir_all(&plans)?;
    fs::write(
        workspace.path().join("plans.json"),
        r#"{"synthetic": true}"#,
    )?;
    let rendered = tone(machine.ffmpeg(), &plans, (550, 2, 0))?;
    let server = testing::server_with(workspace.path(), machine.engine())?;
    let mut session = Session::serve(server);
    mounted(
        &mut session,
        &workspace,
        vec![laid("Musique", "1", &rendered, "2")],
    )
    .await?;
    let aimed = json!({ "checks": true, "network": "reels" });
    let response = inspected(&mut session, aimed).await?;
    session.end().await?;
    let label = advised(&response, "ai_label")?;
    assert_eq!(
        (&label["verdict"], &label["at"]),
        (&json!("review"), &json!("1"))
    );
    Ok(())
}
