//! L'outil `preview` par le protocole : ce qui se refuse à la frontière,
//! avant tout processus, et le tour qui ne laisse rendre qu'une image à la
//! fois.
//!
//! Le serveur d'épreuve câble le moteur d'un poste sans ffmpeg
//! (`testing/render.rs`) : un appel qui l'atteint est refusé par
//! `no_ffmpeg`. C'est l'oracle de l'ordre — un refus du projet, d'un
//! média ou d'une forme qui arrive à la place de `no_ffmpeg` prouve que le
//! moteur n'a pas été demandé, donc que rien n'a sondé le poste. Les refus
//! d'un média importé demandent ffprobe pour l'import, et rendent `Ok(())`
//! sans rien affirmer sur un poste qui ne l'a pas, comme ceux de
//! `tools/media/tests.rs`. Les critères sur de vraies images se jouent
//! contre le binaire (`cmd/svarog-mcp/tests/preview/`).

use std::error::Error as StdError;
use std::process;
use std::time::Duration;

use serde_json::{Value, json};

use crate::testing::{self, Counted, Session, TestResult, Workspace};

/// Une session sur le serveur de production, dans `workspace`.
fn session(workspace: &Workspace) -> Result<Session, Box<dyn StdError>> {
    Ok(Session::serve(testing::server(workspace.path())?))
}

/// Un projet neuf ouvert par `session`.
async fn open(session: &mut Session, workspace: &Workspace) -> TestResult {
    let params = json!({
        "path": workspace.path().join("projet.svarog").to_string_lossy(),
        "name": "Aperçu",
        "frame_rate": "25/1",
        "resolution": { "width": 1920, "height": 1080 },
    });
    let created = session.call("project_new", params).await?;
    if created["isError"] == json!(true) {
        return Err(format!("project_new refusé : {created}").into());
    }
    Ok(())
}

/// La même session, sur un projet neuf, ouvert.
async fn opened(workspace: &Workspace) -> Result<Session, Box<dyn StdError>> {
    let mut session = session(workspace)?;
    open(&mut session, workspace).await?;
    Ok(session)
}

/// Le refus que porte la réponse de `preview` à `arguments`.
async fn refused(session: &mut Session, arguments: Value) -> Result<Value, Box<dyn StdError>> {
    let result = session.call("preview", arguments).await?;
    if result["isError"] != json!(true) {
        return Err(format!("résultat sans refus : {result}").into());
    }
    result
        .get("structuredContent")
        .cloned()
        .ok_or_else(|| format!("contenu structuré absent : {result}").into())
}

/// Le média de test `name` importé dans le projet ouvert de `session` :
/// son identifiant, ou `None` sur un poste sans ffprobe — il n'y aurait
/// rien à importer.
async fn imported(session: &mut Session, name: &str) -> Result<Option<String>, Box<dyn StdError>> {
    // Oracle indépendant des adaptateurs : le système résout `ffprobe` sur
    // le `PATH`, ou ne le trouve pas.
    let probe = process::Command::new("ffprobe")
        .arg("-version")
        .stdout(process::Stdio::null())
        .stderr(process::Stdio::null())
        .status();
    if probe.is_err() {
        return Ok(None);
    }
    let media = testing::fixtures_dir().join(name);
    if !media.is_file() {
        return Err(format!("{} absente : lancer `just fixtures`", media.display()).into());
    }
    let params = json!({ "path": media.to_string_lossy() });
    let result = session.call("media_import", params).await?;
    let id = result["structuredContent"]["media_id"].as_str();
    let id = id.ok_or_else(|| format!("media_import : {result}"))?;
    Ok(Some(id.to_owned()))
}

/// Sans projet ouvert, le refus est `no_project`, et non `no_ffmpeg` : le
/// projet se juge avant que le moteur ne soit demandé.
///
/// Mutation qui la fait tomber : demander le moteur avant de copier ce
/// qui se regarde (`preview.rs`).
#[tokio::test]
async fn without_an_open_project_the_preview_is_refused_before_the_engine_is_asked() -> TestResult {
    let workspace = Workspace::new()?;
    let mut session = session(&workspace)?;
    let refusal = refused(&mut session, json!({ "op": "frame", "at": "1/1" })).await?;
    assert_eq!(refusal["code"], "no_project", "{refusal}");
    Ok(())
}

/// `play` sans projet ouvert est refusé par `no_project`, avant que le
/// moteur ne sonde le poste ; un paramètre de plus est hors schéma, et
/// un instant de départ illisible refusé par `invalid_time`.
///
/// Mutation qui la fait tomber : la file demandée avant la copie du projet
/// (`play.rs`).
#[tokio::test]
async fn play_without_a_project_is_refused_before_the_engine_is_asked() -> TestResult {
    let workspace = Workspace::new()?;
    let mut session = session(&workspace)?;
    let refusal = refused(&mut session, json!({ "op": "play" })).await?;
    assert_eq!(refusal["code"], "no_project", "{refusal}");
    let extra = refused(&mut session, json!({ "op": "play", "at": "1/1" })).await?;
    assert_eq!(extra["code"], "invalid_params", "{extra}");
    let unread = refused(&mut session, json!({ "op": "play", "from": "demain" })).await?;
    assert_eq!(unread["code"], "invalid_time", "{unread}");
    Ok(())
}

/// Un média que l'index ne connaît pas est refusé sous le code du domaine
/// des médias, qui le nomme, avant le moteur.
#[tokio::test]
async fn an_unknown_medium_is_refused_before_the_engine_is_asked() -> TestResult {
    let workspace = Workspace::new()?;
    let mut session = opened(&workspace).await?;
    let arguments = json!({ "op": "frame", "at": "1/1", "media_id": "999" });
    let refusal = refused(&mut session, arguments).await?;
    assert_eq!(refusal["code"], "media_unknown_media", "{refusal}");
    assert_eq!(refusal["details"], json!({ "id": "999" }), "{refusal}");
    Ok(())
}

/// `at` et `media_id` se jugent à la frontière, chacun sous son code et le
/// nom du paramètre fautif.
///
/// Mutation qui la fait tomber : `media_id` jugé sous le nom `source`
/// (`params.rs`).
#[tokio::test]
async fn at_and_media_id_are_judged_at_the_frontier_under_their_own_names() -> TestResult {
    let workspace = Workspace::new()?;
    let mut session = opened(&workspace).await?;
    let decimal = refused(&mut session, json!({ "op": "frame", "at": "2,5" })).await?;
    assert_eq!(decimal["code"], "invalid_time", "{decimal}");
    let parameter = json!({ "parameter": "at" });
    assert_eq!(decimal["details"], parameter, "{decimal}");
    let arguments = json!({ "op": "frame", "at": "1/1", "media_id": "douze" });
    let named = refused(&mut session, arguments).await?;
    assert_eq!(named["code"], "invalid_id", "{named}");
    let parameter = json!({ "parameter": "media_id" });
    assert_eq!(named["details"], parameter, "{named}");
    Ok(())
}

/// Une taille, une op et un champ que le schéma ne publie pas sont hors
/// schéma : `sheet` n'existe qu'avec SV-150, et le `source` du ticket est
/// devenu `media_id` — recopié, il est refusé, jamais ignoré.
#[tokio::test]
async fn an_unknown_size_op_or_field_is_outside_the_schema() -> TestResult {
    let workspace = Workspace::new()?;
    let mut session = opened(&workspace).await?;
    let arguments = json!({ "op": "frame", "at": "1/1", "size": "huge" });
    let size = refused(&mut session, arguments).await?;
    assert_eq!(size["code"], "invalid_params", "{size}");
    let sheet = refused(&mut session, json!({ "op": "sheet", "at": "1/1" })).await?;
    assert_eq!(sheet["code"], "invalid_params", "{sheet}");
    let arguments = json!({ "op": "frame", "at": "1/1", "source": "timeline" });
    let source = refused(&mut session, arguments).await?;
    assert_eq!(source["code"], "invalid_params", "{source}");
    Ok(())
}

/// Un projet ouvert et aucun média nommé : l'appel passe toutes les gardes
/// de la frontière et atteint le moteur, qui n'a pas de ffmpeg ici.
///
/// Mutation qui la fait tomber : l'absence de `media_id` lue comme le
/// média `0` (`params.rs`), inconnu de l'index.
#[tokio::test]
async fn a_judged_call_reaches_the_engine_which_names_the_missing_ffmpeg() -> TestResult {
    let workspace = Workspace::new()?;
    let mut session = opened(&workspace).await?;
    let arguments = json!({ "op": "frame", "at": "00:00:01.000", "media_id": null });
    let refusal = refused(&mut session, arguments).await?;
    assert_eq!(refusal["code"], "no_ffmpeg", "{refusal}");
    let reason = json!({ "reason": "not_found" });
    assert_eq!(refusal["details"], reason, "{refusal}");
    Ok(())
}

/// Un instant hors de la durée d'un média — sa fin, avant zéro — est
/// refusé sous son propre code, avant le moteur ; sa dernière trame passe
/// les gardes et atteint le moteur.
///
/// Mutation qui la fait tomber : la fin du média admise (`>` pour `>=`,
/// `medium.rs`), qui atteint le moteur.
#[tokio::test]
async fn an_instant_outside_a_medium_is_refused_before_the_engine_is_asked() -> TestResult {
    let workspace = Workspace::new()?;
    let mut session = opened(&workspace).await?;
    let Some(id) = imported(&mut session, "testsrc-1080p-10s.mp4").await? else {
        return Ok(());
    };
    for at in ["10/1", "-1/25"] {
        let arguments = json!({ "op": "frame", "at": at, "media_id": id });
        let refusal = refused(&mut session, arguments).await?;
        assert_eq!(refusal["code"], "instant_outside_media", "{at} : {refusal}");
        assert_eq!(refusal["details"], json!({ "media_id": id }), "{refusal}");
    }
    let last = json!({ "op": "frame", "at": "249/25", "media_id": id });
    let reached = refused(&mut session, last).await?;
    assert_eq!(reached["code"], "no_ffmpeg", "{reached}");
    Ok(())
}

/// Un média sans image est refusé par `unsupported`, le refus que
/// `FrameSource` rendrait, mais avant le moteur.
///
/// Mutation qui la fait tomber : un flux audio lu comme une cadence
/// d'image (`medium.rs`), qui atteint le moteur.
#[tokio::test]
async fn a_medium_without_image_is_refused_before_the_engine_is_asked() -> TestResult {
    let workspace = Workspace::new()?;
    let mut session = opened(&workspace).await?;
    let Some(id) = imported(&mut session, "sine-440-10s.wav").await? else {
        return Ok(());
    };
    let arguments = json!({ "op": "frame", "at": "1/1", "media_id": id });
    let refusal = refused(&mut session, arguments).await?;
    assert_eq!(refusal["code"], "unsupported", "{refusal}");
    Ok(())
}

/// Trois sessions demandent chacune une image au même moment : le serveur
/// les rend l'une après l'autre, jamais deux à la fois, et toutes trois
/// aboutissent.
///
/// Mutation qui la fait tomber : le tour rendu avant l'image
/// (`preview.rs`).
#[tokio::test]
async fn images_asked_together_are_rendered_one_at_a_time() -> TestResult {
    let workspace = Workspace::new()?;
    let counted = Counted::new(Duration::from_millis(150));
    let server = testing::server_with(workspace.path(), counted.engine())?;
    let mut sessions: Vec<Session> = (0..3).map(|_| Session::serve(server.session())).collect();
    let first = sessions.first_mut().ok_or("aucune session")?;
    open(first, &workspace).await?;
    let ask = json!({ "name": "preview", "arguments": { "op": "frame", "at": "0/1" } });
    for session in &mut sessions {
        session.send("tools/call", ask.clone()).await?;
    }
    for session in &mut sessions {
        let reply = session.next_reply().await?;
        assert_ne!(reply["result"]["isError"], json!(true), "{reply}");
    }
    assert_eq!(counted.done(), 3, "trois images");
    assert_eq!(counted.most(), 1, "images rendues à la fois");
    Ok(())
}

mod saved;

mod subtitled;
