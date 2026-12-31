//! Un autre projet ouvert pendant une synthèse, par une autre session du
//! même serveur (SV-275) : la voix rangée à côté du premier projet n'entre
//! pas dans le second.
//!
//! La synthèse est tenue en vol ([`Held`]) le temps que l'autre session
//! ferme le premier projet et en crée un second, dans un autre dossier.
//! C'est la fenêtre entre les deux prises du verrou du projet : le dossier
//! de la voix est choisi avant la synthèse, l'import fait après.

use std::fs;

use crate::testing::Held;

use super::concurrency::{ENTERING, dobar_dan, entered, send_call};
use super::*;

/// Un projet neuf en `path`, créé par `session`.
async fn created(session: &mut Session, path: &Path) -> TestResult {
    let params = json!({
        "path": path.to_string_lossy(),
        "name": "Second",
        "frame_rate": "25/1",
        "resolution": { "width": 1920, "height": 1080 },
    });
    success(&session.call("project_new", params).await?)?;
    Ok(())
}

#[tokio::test]
async fn a_voice_said_for_one_project_is_not_imported_into_the_next_one() -> TestResult {
    let workspace = Workspace::new()?;
    let fake = fake(&workspace)?;
    let (held, release) = Held::new(Arc::clone(&fake));
    let server = testing::server_speaking(workspace.path(), testing::speaking(&held).0)?;
    let mut speaker = Session::serve(server.clone());
    let mut other = Session::serve(server);
    open(&mut speaker, &workspace).await?;
    let second = workspace.path().join("second");
    fs::create_dir_all(&second)?;

    send_call(&mut speaker, "speech_synthesize", dobar_dan()).await?;
    let inside = entered(&held, 1, ENTERING).await;
    success(&other.call("project_close", json!({})).await?)?;
    created(&mut other, &second.join("second.svarog")).await?;
    release.send(())?;
    let reply = speaker.next_reply().await?;
    let listed = success(&other.call("media_list", json!({})).await?)?.clone();
    speaker.end().await?;
    other.end().await?;

    assert!(inside, "la synthèse n'est jamais entrée dans le moteur");
    assert_eq!(
        reply["result"]["structuredContent"]["code"],
        json!("project_changed"),
        "{reply}"
    );
    assert_eq!(listed["media"], json!([]), "{listed}");
    assert_eq!(
        files(&workspace.path().join("voix"))?.len(),
        1,
        "la voix payée reste rangée à côté du premier projet"
    );
    assert_eq!(files(&second.join("voix"))?, Vec::<String>::new());
    assert_eq!(fake.synthesized(), 1);
    Ok(())
}
