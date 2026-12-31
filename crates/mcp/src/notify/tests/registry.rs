//! Ce que le registre garde, et ce qu'un abonné mort ou bloqué coûte à
//! l'écriture des autres : rien.

use crate::testing::Journal;

use super::*;

/// Combien de sessions chaque manche ouvre, abonne puis ferme.
const ROUND: usize = 8;

/// Le sixième critère de SV-276 : après trois manches de sessions
/// abonnées puis fermées, la moitié par leur fin, l'autre lâchée, le
/// registre ne tient plus que l'abonné resté vivant.
///
/// Tue, mutations jouées : la place qui ne se retire pas à sa chute ; le
/// serveur d'une session qui garde la place de celui dont il vient.
#[tokio::test(start_paused = true)]
async fn the_registry_holds_only_the_live_subscribers() -> TestResult {
    let workspace = Workspace::new()?;
    let (server, mut agent) = on_a_cut(&workspace).await?;
    let mut window = subscribed(&server).await?;

    for _ in 0..3 {
        let mut round = Vec::new();
        for _ in 0..ROUND {
            round.push(subscribed(&server).await?);
        }
        settled(&server, ROUND + 1).await?;
        let lapsed = round.split_off(ROUND / 2);
        for session in round {
            session.end().await?;
        }
        drop(lapsed);
        settled(&server, 1).await?;
    }
    let fade = fade(&mut agent).await?;
    done(&mut agent, "timeline_edit", fade).await?;
    window.notified(1).await?;
    assert_eq!(updates(&mut window).await?, 1);

    agent.end().await?;
    window.end().await?;
    Ok(())
}

/// Le cinquième critère de SV-276 : la session d'un abonné a perdu son
/// transport, sa place survivant dans un clone de son serveur. L'écriture
/// de l'agent aboutit et avance l'historique, l'envoi refusé retire
/// l'abonné, et son erreur n'est journalisée qu'une fois, là où elle meurt.
///
/// Tue, mutations jouées : l'abonné gardé après un envoi refusé ; l'envoi
/// refusé que rien ne journalise.
#[tokio::test(start_paused = true)]
async fn a_dead_subscriber_fails_no_write_and_leaves_the_registry() -> TestResult {
    let (journal, _subscribed) = Journal::on_this_thread("svarog_mcp=debug,rmcp=off");
    let workspace = Workspace::new()?;
    let (server, mut agent) = on_a_cut(&workspace).await?;
    let survivor = server.session();
    let mut dead = Session::serve(survivor.clone());
    subscribe(&mut dead).await?;
    dead.end().await?;
    assert_eq!(server.subscribed(), 1);
    let fade = fade(&mut agent).await?;

    let posed = done(&mut agent, "timeline_edit", fade).await?;
    assert_eq!(posed["history_position"], json!(1), "{posed}");
    settled(&server, 0).await?;
    let undone = done(&mut agent, "timeline_undo", json!({})).await?;
    assert_eq!(undone["history_position"], json!(0), "{undone}");
    let lost = journal
        .lines()
        .into_iter()
        .filter(|line| line.contains("abonné perdu"))
        .count();
    assert_eq!(lost, 1, "{:#?}", journal.lines());

    drop(survivor);
    agent.end().await?;
    Ok(())
}

/// Un abonné qui ne lit pas son flux ne retient aucune écriture : l'agent
/// en fait cinquante, en cinq salves espacées de 300 ms, pendant que le
/// relais de l'abonné reste bloqué sur son premier envoi. Ce relais ne
/// garde qu'un réveil, quel que soit le temps passé : l'abonné, quand il
/// lit enfin, reçoit deux notifications, la bloquée et celle qui les fond
/// toutes.
///
/// Tue, mutations jouées : un réveil perdu s'il sonne pendant un envoi ;
/// deux envois par réveil ; un envoi détaché par réveil, qui ne bloque
/// plus le relais et que son rythme ne borne qu'au temps, une notification
/// de plus par salve.
#[tokio::test(start_paused = true)]
async fn a_subscriber_that_reads_nothing_holds_back_no_write() -> TestResult {
    let workspace = Workspace::new()?;
    let (server, mut agent) = on_a_cut(&workspace).await?;
    let mut window = Session::narrow(server.session());
    subscribe(&mut window).await?;
    let fade = fade(&mut agent).await?;
    let removal = removal(&fade);

    let writes = async {
        for _ in 0..5 {
            for _ in 0..5 {
                done(&mut agent, "timeline_edit", fade.clone()).await?;
                done(&mut agent, "timeline_edit", removal.clone()).await?;
            }
            tokio::time::sleep(Duration::from_millis(300)).await;
        }
        Ok::<_, Box<dyn StdError>>(())
    };
    tokio::time::timeout(PATIENCE, writes)
        .await
        .map_err(|_| "l'agent attend l'abonné qui ne lit pas")??;
    window.notified(2).await?;
    assert_eq!(updates(&mut window).await?, 2);

    agent.end().await?;
    window.end().await?;
    Ok(())
}
