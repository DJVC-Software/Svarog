//! Les six formes de SV-272 par le protocole, sur une vraie session :
//! chacune écrit ce qu'elle nomme, puis `timeline_undo` la défait et rend
//! dans `undone` le mot même écrit dans `op`.
//!
//! Le projet ouvert porte [`fixtures::multitrack`], écrit sur le disque
//! (`testing::written`) : deux plans sur « V1 », une voix sur « A1 », sans
//! `media_import`, donc sans ffmpeg. Le mot attendu dans `undone` est la
//! variable même passée en `op` : une étiquette qui en différerait d'un
//! caractère fait tomber l'épreuve. Une forme qui porte plusieurs
//! variantes du domaine les joue toutes, une par appel.

use std::error::Error as StdError;

use serde_json::{Value, json};
use svarog_timeline::fixtures;

use crate::testing::{self, Session, TestResult, Workspace};

use super::super::EDIT;

/// Une session sur le projet de [`fixtures::multitrack`], et ce que l'agent
/// en a lu : la piste « V1 », son premier plan, la voix de « A1 ».
struct Opened {
    session: Session,
    video: Value,
    shot: Value,
    voice: Value,
}

/// Ouvre le projet de [`fixtures::multitrack`] et y lit les identifiants.
async fn opened(workspace: &Workspace) -> Result<Opened, Box<dyn StdError>> {
    let path = workspace.path().join("multipiste.svarog");
    testing::written(&path, "Multipiste", fixtures::multitrack()?)?;
    let mut session = Session::serve(testing::server(workspace.path())?);
    done(
        &mut session,
        "project_open",
        json!({ "path": path.to_string_lossy() }),
    )
    .await?;
    let page = done(&mut session, "timeline_inspect", json!({})).await?;
    let video = page["tracks"][0]["track_id"].clone();
    let audio = page["tracks"][1]["track_id"].clone();
    let on = |track: &Value| -> Result<Value, Box<dyn StdError>> {
        let clips = page["clips"].as_array().ok_or("page sans clips")?;
        let clip = clips.iter().find(|clip| clip["track_id"] == *track);
        Ok(clip.ok_or("piste sans clip")?["id"].clone())
    };
    let (shot, voice) = (on(&video)?, on(&audio)?);
    Ok(Opened {
        session,
        video,
        shot,
        voice,
    })
}

/// Le contenu structuré d'un appel qui aboutit ; une erreur sinon.
async fn done(
    session: &mut Session,
    tool: &str,
    arguments: Value,
) -> Result<Value, Box<dyn StdError>> {
    let result = session.call(tool, arguments).await?;
    if result["isError"] == json!(true) {
        return Err(format!("{tool} refusé : {result}").into());
    }
    Ok(result["structuredContent"].clone())
}

/// Joue `writes`, toutes sous `op`, et rend la page lue après elles ; puis
/// les défait d'un `timeline_undo` d'autant de pas, exige `op` autant de
/// fois dans `undone`, et la timeline d'avant relue.
async fn round_trip(
    session: &mut Session,
    op: &str,
    writes: Vec<Value>,
) -> Result<Value, Box<dyn StdError>> {
    let before = testing::timeline_of(done(session, "timeline_inspect", json!({})).await?)?;
    let steps = writes.len();
    for mut write in writes {
        write["op"] = json!(op);
        done(session, EDIT, write).await?;
    }
    let after = done(session, "timeline_inspect", json!({})).await?;
    let undo = done(session, "timeline_undo", json!({ "steps": steps })).await?;
    assert_eq!(undo["undone"], json!(vec![op; steps]), "{undo}");
    let undone = testing::timeline_of(done(session, "timeline_inspect", json!({})).await?)?;
    assert_eq!(undone, before, "la timeline d'avant {op}");
    Ok(after)
}

/// L'entrée de la page qui porte l'identifiant `id`.
fn entry<'a>(page: &'a Value, id: &Value) -> Result<&'a Value, Box<dyn StdError>> {
    page["clips"]
        .as_array()
        .and_then(|clips| clips.iter().find(|clip| clip["id"] == *id))
        .ok_or_else(|| format!("clip {id} absent : {page}").into())
}

/// `set_track`, ses trois champs un par appel : le nom, le silence, le
/// verrou relus, puis trois `set_track` dans `undone`.
///
/// Tue : `RenameTrack`, `SetMuted` ou `SetLocked` nommé autrement que
/// `set_track` ; un champ qui écrirait le réglage d'un autre.
#[tokio::test]
async fn set_track_is_undone_under_set_track_whichever_field_it_wrote() -> TestResult {
    let workspace = Workspace::new()?;
    let Opened {
        mut session, video, ..
    } = opened(&workspace).await?;
    let writes = vec![
        json!({ "track_id": video, "name": "Caméra" }),
        json!({ "track_id": video, "muted": true }),
        json!({ "track_id": video, "locked": true }),
    ];
    let after = round_trip(&mut session, "set_track", writes).await?;
    session.end().await?;
    let track = &after["tracks"][0];
    assert_eq!(
        (&track["name"], &track["muted"], &track["locked"]),
        (&json!("Caméra"), &json!(true), &json!(true)),
        "{after}"
    );
    Ok(())
}

/// `set_clip`, ses deux champs un par appel : le plan désactivé, puis à
/// vitesse double, sa fin ramenée de 2 s à 1 s ; puis deux `set_clip` dans
/// `undone`.
///
/// Tue : `SetEnabled` ou `SetSpeed` nommé autrement que `set_clip` ;
/// `enabled` joué en vitesse ou l'inverse.
#[tokio::test]
async fn set_clip_is_undone_under_set_clip_whichever_field_it_wrote() -> TestResult {
    let workspace = Workspace::new()?;
    let Opened {
        mut session, shot, ..
    } = opened(&workspace).await?;
    let writes = vec![
        json!({ "clip_id": shot, "enabled": false }),
        json!({ "clip_id": shot, "speed": "2/1" }),
    ];
    let after = round_trip(&mut session, "set_clip", writes).await?;
    session.end().await?;
    let clip = entry(&after, &shot)?;
    assert_eq!(
        (&clip["enabled"], &clip["speed"], &clip["end"]),
        (&json!(false), &json!("2/1"), &json!("1/1")),
        "{after}"
    );
    Ok(())
}

/// `link` : le plan et la voix relus dans un même groupe, puis `link` dans
/// `undone`.
///
/// Tue : `Link` nommé autrement que `link` ; un lien qui n'écrirait rien.
#[tokio::test]
async fn link_is_undone_under_link() -> TestResult {
    let workspace = Workspace::new()?;
    let Opened {
        mut session,
        shot,
        voice,
        ..
    } = opened(&workspace).await?;
    let writes = vec![json!({ "clip_ids": [shot, voice] })];
    let after = round_trip(&mut session, "link", writes).await?;
    session.end().await?;
    let group = &entry(&after, &shot)?["link_group_id"];
    assert!(group.is_string(), "{after}");
    assert_eq!(&entry(&after, &voice)?["link_group_id"], group);
    Ok(())
}

/// `unlink` sur un groupe de deux : les deux membres relus hors de tout
/// groupe, puis `unlink` dans `undone`, et le lien d'avant revenu.
///
/// Tue : `Unlink` nommé autrement que `unlink` ; un délien sans effet.
#[tokio::test]
async fn unlink_is_undone_under_unlink() -> TestResult {
    let workspace = Workspace::new()?;
    let Opened {
        mut session,
        shot,
        voice,
        ..
    } = opened(&workspace).await?;
    let link = json!({ "op": "link", "clip_ids": [shot, voice] });
    done(&mut session, EDIT, link).await?;
    let after = round_trip(&mut session, "unlink", vec![json!({ "clip_id": voice })]).await?;
    session.end().await?;
    assert_eq!(
        entry(&after, &voice)?["link_group_id"],
        json!(null),
        "{after}"
    );
    assert_eq!(
        entry(&after, &shot)?["link_group_id"],
        json!(null),
        "{after}"
    );
    Ok(())
}

/// `set_marker` : le marqueur relu, puis `set_marker` dans `undone`.
///
/// Tue : `AddMarker` nommé autrement que `set_marker` (`add_marker`, le
/// nom d'avant SV-272).
#[tokio::test]
async fn set_marker_is_undone_under_set_marker() -> TestResult {
    let workspace = Workspace::new()?;
    let Opened { mut session, .. } = opened(&workspace).await?;
    let posed = json!({ "at": "2/1", "label": "Coupe", "color": "red" });
    let after = round_trip(&mut session, "set_marker", vec![posed]).await?;
    session.end().await?;
    let labels: Vec<&Value> = after["markers"]
        .as_array()
        .ok_or("marqueurs absents")?
        .iter()
        .map(|marker| &marker["label"])
        .collect();
    assert_eq!(labels, [&json!("Coupe")], "{after}");
    Ok(())
}

/// `remove_marker` sur le premier de deux marqueurs que l'outil a posés au
/// même instant : retiré, puis `remove_marker` dans `undone`, et le
/// marqueur revenu à son rang, devant l'autre. La page liste les marqueurs
/// d'un même instant dans leur ordre : la timeline d'avant le compare.
///
/// Tue : `RemoveMarker` nommé autrement que `remove_marker` ; le marqueur
/// reposé après ceux de son instant, et non à son rang.
#[tokio::test]
async fn remove_marker_is_undone_under_remove_marker() -> TestResult {
    let workspace = Workspace::new()?;
    let Opened { mut session, .. } = opened(&workspace).await?;
    let mut posed = Vec::new();
    for label in ["Coupe", "Reprise"] {
        let marker = json!({ "op": "set_marker", "at": "2/1", "label": label, "color": "red" });
        posed.push(done(&mut session, EDIT, marker).await?["created_marker_ids"][0].clone());
    }
    let writes = vec![json!({ "marker_id": posed[0] })];
    let after = round_trip(&mut session, "remove_marker", writes).await?;
    session.end().await?;
    let left: Vec<&Value> = after["markers"]
        .as_array()
        .ok_or("marqueurs absents")?
        .iter()
        .map(|marker| &marker["id"])
        .collect();
    assert_eq!(left, [&posed[1]], "{after}");
    Ok(())
}

/// `set_track { locked: true }`, puis une écriture sur la piste : refusée
/// en `track_locked`, sous `command`, et `history_position` relu par
/// `timeline_inspect` reste celui du verrou.
///
/// Tue : `locked` écrit dans `muted`, ou pas écrit ; un refus qui poserait
/// un pas d'historique.
#[tokio::test]
async fn a_track_locked_by_set_track_refuses_a_write_and_keeps_the_rank() -> TestResult {
    let workspace = Workspace::new()?;
    let Opened {
        mut session,
        video,
        shot,
        ..
    } = opened(&workspace).await?;
    let lock = json!({ "op": "set_track", "track_id": video, "locked": true });
    done(&mut session, EDIT, lock).await?;
    let before = done(&mut session, "timeline_inspect", json!({})).await?;
    let write = json!({ "op": "ripple_delete", "track_id": video, "clip_id": shot });
    let refused = session.call(EDIT, write).await?;
    let after = done(&mut session, "timeline_inspect", json!({})).await?;
    session.end().await?;
    assert_eq!(refused["isError"], json!(true), "{refused}");
    let content = &refused["structuredContent"];
    assert_eq!(content["code"], json!("command"), "{refused}");
    assert_eq!(content["details"]["source"]["code"], json!("track_locked"));
    assert_eq!(before["history_position"], json!(1), "{before}");
    assert_eq!(after["history_position"], json!(1), "{after}");
    assert_eq!(after, before);
    Ok(())
}
