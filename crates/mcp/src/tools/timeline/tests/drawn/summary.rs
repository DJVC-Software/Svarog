//! Le résumé : la cadence et la résolution du projet, l'état de chaque
//! piste.

use super::*;

/// Ni `24/1`, ni `23.976` : la fraction que `project_new` a reçue, que
/// l'interface lit pour sa grille de trames au lieu d'écrire 24 dans son
/// code. Arrondie ou recalculée, elle ne se relirait pas telle quelle.
///
/// La résolution relue au même appel, 1080p, est le second point de celle
/// de l'épreuve à 720p, comme `25/1` y est le second point de la cadence :
/// une valeur écrite en dur dans l'outil passe l'une des deux épreuves,
/// jamais les deux.
///
/// Tue : la cadence arrondie, passée par un flottant, retirée, ou figée à
/// `25/1` ; la résolution figée à 720p.
#[tokio::test]
async fn a_project_created_at_24000_1001_reads_back_at_24000_1001() -> TestResult {
    let workspace = Workspace::new()?;
    let resolution = json!({ "width": 1920, "height": 1080 });
    let mut session = created(&workspace, "24000/1001", resolution).await?;
    let read = inspected(&mut session).await?;
    session.end().await?;
    assert_eq!(read["frame_rate"], json!("24000/1001"), "{read}");
    let expected = json!({ "width": 1920, "height": 1080 });
    assert_eq!(read["resolution"], expected, "{read}");
    Ok(())
}

/// 720p, que ni les fixtures ni les autres épreuves n'emploient, et la
/// cadence relue au même appel, `25/1`.
///
/// Tue : la résolution inversée, retirée, ou figée à 1080p ; la cadence
/// figée à `24000/1001`.
#[tokio::test]
async fn the_summary_carries_the_resolution_the_project_was_created_at() -> TestResult {
    let workspace = Workspace::new()?;
    let resolution = json!({ "width": 1280, "height": 720 });
    let mut session = created(&workspace, "25/1", resolution).await?;
    let read = inspected(&mut session).await?;
    session.end().await?;
    let expected = json!({ "width": 1280, "height": 720 });
    assert_eq!(read["resolution"], expected, "{read}");
    assert_eq!(read["frame_rate"], json!("25/1"), "{read}");
    Ok(())
}

/// Les deux moitiés du critère dans le même test : le champ se lit sur
/// l'état même qui refuse l'écriture, et le refus nomme la piste que le
/// résumé dit verrouillée. Lu avant le verrou, il dit `false` : un champ
/// toujours vrai ne passerait pas.
#[tokio::test]
async fn a_track_locked_by_the_domain_reads_locked_and_refuses_a_write_in_track_locked()
-> TestResult {
    let workspace = Workspace::new()?;
    let (mut session, server, drawn) = opened(&workspace).await?;
    let before = inspected(&mut session).await?;
    on_the_domain(&server, |editor| editor.set_locked(drawn.video, true))?;
    let after = inspected(&mut session).await?;
    let write = json!({
        "op": "ripple_delete",
        "track_id": decimal(drawn.video)?,
        "clip_id": decimal(drawn.lone)?,
    });
    let refused = session.call("timeline_edit", write).await?;
    session.end().await?;
    assert_eq!(before["tracks"][0]["locked"], json!(false), "{before}");
    assert_eq!(after["tracks"][0]["locked"], json!(true), "{after}");
    assert_eq!(
        after["tracks"][1]["locked"],
        json!(false),
        "« A1 » : {after}"
    );
    assert_eq!(refused["isError"], json!(true), "{refused}");
    let source = &refused["structuredContent"]["details"]["source"];
    assert_eq!(source["code"], json!("track_locked"), "{refused}");
    assert_eq!(source["details"]["track"], after["tracks"][0]["track_id"]);
    Ok(())
}

/// Muette par le domaine, la piste de la voix le dit, et elle seule ; lue
/// avant, elle ne l'était pas.
#[tokio::test]
async fn a_track_muted_by_the_domain_reads_muted() -> TestResult {
    let workspace = Workspace::new()?;
    let (mut session, server, drawn) = opened(&workspace).await?;
    let before = inspected(&mut session).await?;
    on_the_domain(&server, |editor| editor.set_muted(drawn.audio, true))?;
    let after = inspected(&mut session).await?;
    session.end().await?;
    assert_eq!(before["tracks"][1]["muted"], json!(false), "{before}");
    assert_eq!(after["tracks"][1]["muted"], json!(true), "{after}");
    assert_eq!(
        after["tracks"][0]["muted"],
        json!(false),
        "« V1 » : {after}"
    );
    Ok(())
}
