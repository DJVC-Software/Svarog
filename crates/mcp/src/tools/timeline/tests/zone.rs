//! Les zones à éviter et la zone sûre par le protocole (SV-477, SV-478) :
//! un titre posé sur le sujet donne `text_over_subject`, `safe_zone` lui
//! conseille une place libre, et `fix` l'y pose.

use crate::testing::{self, Machine, Session, Workspace};

use super::checks::{laid, mounted, tone};
use super::*;

/// Le sujet, au milieu de l'image verticale.
fn subject() -> Value {
    json!([{ "x": 30, "y": 40, "w": 40, "h": 20 }])
}

/// La réponse du contrôle sous `arguments`.
async fn inspected(session: &mut Session, arguments: Value) -> Result<Value, Box<dyn StdError>> {
    let result = session.call("timeline_inspect", arguments).await?;
    assert_ne!(result["isError"], json!(true), "{result}");
    Ok(result["structuredContent"].clone())
}

/// Les codes des alertes de `response`.
fn codes(response: &Value) -> Vec<String> {
    response["alerts"]
        .as_array()
        .map(|alerts| {
            alerts
                .iter()
                .map(|alert| alert["code"].to_string())
                .collect()
        })
        .unwrap_or_default()
}

/// Un projet monté, une voix de deux secondes et « Au centre » au milieu
/// de l'image la première seconde.
async fn titled(machine: &Machine, workspace: &Workspace) -> Result<Session, Box<dyn StdError>> {
    let voice = tone(machine.ffmpeg(), workspace.path(), (440, 2, 0))?;
    let server = testing::server_with(workspace.path(), machine.engine())?;
    let mut session = Session::serve(server);
    let titles = json!({ "op": "add_track", "kind": "text", "name": "Titres" });
    mounted(
        &mut session,
        workspace,
        vec![titles, laid("Voix A", "0", &voice, "2")],
    )
    .await?;
    let created = session
        .call(
            "text_layer_edit",
            json!({ "op": "create", "track": "Titres",
                "range": { "start": "0", "duration": "1" }, "content": "Au centre",
                "style": { "font_family": "Liberation Sans", "size_px": 48, "align": "center" } }),
        )
        .await?;
    assert_ne!(created["isError"], json!(true), "{created}");
    Ok(session)
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn a_title_on_the_subject_is_alerted_then_moved_off_it_by_fix() -> TestResult {
    let Some(machine) = Machine::detect().await? else {
        return Ok(());
    };
    let workspace = Workspace::new()?;
    let mut session = titled(&machine, &workspace).await?;
    let watched = json!({ "checks": true, "avoid": subject() });
    let before = inspected(&mut session, watched.clone()).await?;
    assert!(
        codes(&before).contains(&"\"text_over_subject\"".to_owned()),
        "{before}"
    );
    let fixing = json!({ "checks": true, "avoid": subject(), "network": "tiktok", "fix": true });
    let fixed = inspected(&mut session, fixing).await?;
    let advice = fixed["advice"].as_array().ok_or("advice")?;
    let safe = advice
        .iter()
        .find(|tip| tip["code"] == "safe_zone")
        .ok_or("safe_zone")?;
    assert_eq!(safe["suggested"][0]["y"], json!(61), "{safe}");
    assert_eq!(fixed["fixed"], json!(1), "{fixed}");
    let after = inspected(&mut session, watched).await?;
    session.end().await?;
    assert!(
        !codes(&after).contains(&"\"text_over_subject\"".to_owned()),
        "{after}"
    );
    Ok(())
}

#[tokio::test]
async fn avoid_goes_with_checks_and_fix_with_a_network() -> TestResult {
    let workspace = Workspace::new()?;
    let mut session = Session::serve(testing::server(workspace.path())?);
    for arguments in [
        json!({ "avoid": subject() }),
        json!({ "checks": true, "fix": true }),
    ] {
        let result = session.call("timeline_inspect", arguments.clone()).await?;
        assert_eq!(result["isError"], json!(true), "{arguments}");
        assert_eq!(
            result["structuredContent"]["code"],
            json!("exclusive_params"),
            "{result}"
        );
    }
    session.end().await?;
    Ok(())
}
