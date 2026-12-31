//! Le contrôle du mix sous master (SV-475) : mesuré après lui, il ne
//! signale plus une sonie que le master corrige.

use crate::testing::{self, Machine, Session, Workspace};

use super::checks::{laid, mounted, tone};
use super::*;

/// Le contrôle du projet ouvert.
async fn checked(session: &mut Session) -> Result<Value, Box<dyn StdError>> {
    let result = session
        .call("timeline_inspect", json!({ "checks": true }))
        .await?;
    assert_ne!(result["isError"], json!(true), "{result}");
    Ok(result["structuredContent"].clone())
}

/// Les codes des alertes de `response`.
fn codes(response: &Value) -> Vec<String> {
    let alerts = response["alerts"].as_array().cloned().unwrap_or_default();
    alerts
        .iter()
        .filter_map(|alert| alert["code"].as_str().map(str::to_owned))
        .collect()
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn a_quiet_mix_under_a_master_is_measured_at_its_target_and_not_flagged() -> TestResult {
    let Some(machine) = Machine::detect().await? else {
        return Ok(());
    };
    let workspace = Workspace::new()?;
    // Un sinus à −28 dBFS : vers −32 LUFS, bien sous la cible.
    let voice = tone(machine.ffmpeg(), workspace.path(), (440, 3, -10))?;
    let server = testing::server_with(workspace.path(), machine.engine())?;
    let mut session = Session::serve(server);
    mounted(
        &mut session,
        &workspace,
        vec![laid("Voix A", "0", &voice, "3")],
    )
    .await?;
    let before = checked(&mut session).await?;
    assert!(codes(&before).contains(&"loudness".to_owned()), "{before}");
    let set = json!({ "op": "master_set", "lufs": -16, "true_peak": -1 });
    let master = session.call("audio_edit", set).await?;
    assert_ne!(master["isError"], json!(true), "{master}");
    let after = checked(&mut session).await?;
    session.end().await?;
    assert!(!codes(&after).contains(&"loudness".to_owned()), "{after}");
    let lufs = after["integrated_lufs"].as_f64().ok_or("sans sonie")?;
    assert!((lufs + 16.0).abs() <= 0.5, "mesuré après master : {after}");
    Ok(())
}

#[tokio::test]
async fn a_master_is_read_by_inspect_undone_and_refused_out_of_bounds() -> TestResult {
    let workspace = Workspace::new()?;
    let mut session = Session::serve(testing::server(workspace.path())?);
    let project = json!({
        "path": workspace.path().join("m.svarog").to_string_lossy(),
        "name": "M", "frame_rate": "25/1",
        "resolution": { "width": 1080, "height": 1920 },
    });
    session.call("project_new", project).await?;
    let set = session
        .call(
            "audio_edit",
            json!({ "op": "master_set", "lufs": -14, "true_peak": -1 }),
        )
        .await?;
    assert_eq!(
        set["structuredContent"]["master"],
        json!({ "lufs": -14.0, "true_peak": -1.0 }),
        "{set}"
    );
    let page = session.call("timeline_inspect", json!({})).await?;
    assert_eq!(page["structuredContent"]["master"]["lufs"], json!(-14.0));
    let undone = session.call("timeline_undo", json!({})).await?;
    assert_eq!(undone["structuredContent"]["undone"], json!(["master_set"]));
    let page = session.call("timeline_inspect", json!({})).await?;
    assert_eq!(page["structuredContent"].get("master"), None, "{page}");
    let refused = session
        .call("audio_edit", json!({ "op": "master_set", "lufs": -2 }))
        .await?;
    session.end().await?;
    assert_eq!(refused["isError"], json!(true), "{refused}");
    Ok(())
}
