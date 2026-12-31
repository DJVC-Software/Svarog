//! Deux sessions sur deux clones d'un même serveur (SV-275) : ce que le
//! transport HTTP donne à deux clients, rejoué sans lui. Le projet est
//! celui des deux, et sa fermeture aussi.

use crate::SvarogServer;

use super::*;

/// Deux sessions, chacune sur son clone du même serveur.
fn two_sessions(workspace: &Workspace) -> Result<(Session, Session), Box<dyn StdError>> {
    let server = testing::server(workspace.path())?;
    Ok((Session::serve(server.clone()), Session::serve(server)))
}

/// Les noms des pistes que `timeline_inspect` montre à `session`.
async fn track_names(session: &mut Session) -> Result<Vec<String>, Box<dyn StdError>> {
    let page = session.call("timeline_inspect", json!({})).await?;
    let tracks = success(&page)?["tracks"]
        .as_array()
        .ok_or_else(|| format!("pistes absentes : {page}"))?
        .iter()
        .filter_map(|track| track["name"].as_str().map(str::to_owned))
        .collect();
    Ok(tracks)
}

/// Un projet ouvert par une session l'est pour l'autre : elle y lit, et
/// son propre `project_open` est refusé par `already_open`, même sur le
/// même fichier.
#[tokio::test]
async fn a_project_opened_by_one_session_is_open_for_the_other() -> TestResult {
    let workspace = Workspace::new()?;
    let path = workspace.path().join("partage.svarog");
    let (mut first, mut second) = two_sessions(&workspace)?;
    success(
        &first
            .call("project_new", new_params(&path, "Partage"))
            .await?,
    )?;
    let added = json!({ "op": "add_track", "kind": "video", "name": "V1" });
    success(&first.call("timeline_edit", added).await?)?;

    assert_eq!(track_names(&mut second).await?, ["V1"]);
    let reopened = json!({ "path": path.to_string_lossy() });
    assert_eq!(
        refused_code(&mut second, "project_open", reopened).await?,
        "already_open"
    );
    first.end().await?;
    second.end().await?;
    Ok(())
}

/// Le choix du ticket : une fermeture vaut pour toutes les sessions. Celle
/// qui travaillait reçoit `no_project`, rouvre le fichier, et retrouve ce
/// qui a été sauvegardé — que l'autre session voit de nouveau aussitôt.
#[tokio::test]
async fn closing_from_one_session_closes_for_the_other_which_reopens_the_saved_file() -> TestResult
{
    let workspace = Workspace::new()?;
    let path = workspace.path().join("partage.svarog");
    let (mut worker, mut closer) = two_sessions(&workspace)?;
    success(
        &worker
            .call("project_new", new_params(&path, "Partage"))
            .await?,
    )?;
    let saved = json!({ "op": "add_track", "kind": "video", "name": "sauvegardée" });
    success(&worker.call("timeline_edit", saved).await?)?;
    success(&worker.call("project_save", json!({})).await?)?;
    let unsaved = json!({ "op": "add_track", "kind": "audio", "name": "perdue" });
    success(&worker.call("timeline_edit", unsaved).await?)?;

    success(&closer.call("project_close", json!({})).await?)?;
    assert_eq!(
        refused_code(&mut worker, "timeline_inspect", json!({})).await?,
        "no_project"
    );
    let reopened = json!({ "path": path.to_string_lossy() });
    success(&worker.call("project_open", reopened).await?)?;
    assert_eq!(track_names(&mut worker).await?, ["sauvegardée"]);
    assert_eq!(track_names(&mut closer).await?, ["sauvegardée"]);
    worker.end().await?;
    closer.end().await?;
    Ok(())
}

/// Les sessions qui écrivent en même temps, sur autant de fils.
const WRITERS: u64 = 8;

/// Les écritures de chacune, par manche : huit fois douze tient sous la
/// profondeur d'historique du serveur d'épreuve (100), au-delà de laquelle
/// la position cesse d'avancer.
const EDITS: u64 = 12;

/// Les manches, chacune sur un projet neuf.
const ROUNDS: u64 = 10;

/// Les positions d'historique que rendent `EDITS` ajouts de piste de
/// `session`. L'erreur revient en texte : celle de la session n'est pas
/// `Send`, et ne traverserait pas la jonction de la tâche.
async fn positions(mut session: Session, writer: u64) -> Result<Vec<u64>, String> {
    let mut seen = Vec::new();
    for edit in 0..EDITS {
        let name = format!("{writer}-{edit}");
        let added = json!({ "op": "add_track", "kind": "audio", "name": name });
        let result = session
            .call("timeline_edit", added)
            .await
            .map_err(|error| error.to_string())?;
        let position = result["structuredContent"]["history_position"]
            .as_u64()
            .ok_or_else(|| format!("history_position absent : {result}"))?;
        seen.push(position);
    }
    session.end().await.map_err(|error| error.to_string())?;
    Ok(seen)
}

/// Une manche : un projet neuf, `WRITERS` sessions qui y écrivent en même
/// temps, et les positions qu'elles ont rendues, triées.
async fn round(server: &SvarogServer, path: &Path) -> Result<Vec<u64>, Box<dyn StdError>> {
    let mut opener = Session::serve(server.clone());
    success(
        &opener
            .call("project_new", new_params(path, "Concurrence"))
            .await?,
    )?;
    let writers: Vec<_> = (0..WRITERS)
        .map(|writer| tokio::spawn(positions(Session::serve(server.clone()), writer)))
        .collect();
    let mut all = Vec::new();
    for writer in writers {
        all.extend(writer.await??);
    }
    success(&opener.call("project_close", json!({})).await?)?;
    opener.end().await?;
    all.sort_unstable();
    Ok(all)
}

/// Des écritures de plusieurs sessions sur plusieurs fils : chacune rend
/// la position de sa propre écriture, si bien que les positions rendues
/// sont exactement 1 à `WRITERS × EDITS`, chacune une fois. Une écriture
/// qui relirait sa position sous une seconde prise du verrou rendrait
/// parfois celle d'une écriture d'une autre session, tombée entre les deux
/// prises.
///
/// L'entrelacement n'est pas provoqué, il est rendu probable : huit
/// sessions sur quatre fils, dix manches. Aucun point d'arrêt ne s'insère
/// entre deux prises que le code juste ne fait pas.
#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn parallel_edits_from_many_sessions_each_report_a_position_of_their_own() -> TestResult {
    let workspace = Workspace::new()?;
    let server = testing::server(workspace.path())?;
    let expected: Vec<u64> = (1..=WRITERS * EDITS).collect();
    for manche in 0..ROUNDS {
        let path = workspace
            .path()
            .join(format!("concurrence-{manche}.svarog"));
        let all = round(&server, &path).await?;
        assert_eq!(all, expected, "manche {manche}");
    }
    Ok(())
}
