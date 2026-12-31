//! À qui une écriture est dite : à chaque autre abonné, une fois, et
//! jamais à la session qui l'a faite.

use super::*;

/// Le premier critère de SV-276, sur trois abonnés : une écriture de
/// l'agent arrive une fois chez chacun des deux autres et aucune chez lui ;
/// l'écriture suivante, d'un autre, arrive une fois chez l'agent, et pas
/// chez son auteur.
///
/// Tue, mutations jouées : l'émettrice réveillée avec les autres ; deux
/// envois par réveil ; seul le premier abonné réveillé.
#[tokio::test(start_paused = true)]
async fn a_write_reaches_every_other_subscriber_once_and_never_its_writer() -> TestResult {
    let workspace = Workspace::new()?;
    let (server, mut agent) = on_a_cut(&workspace).await?;
    subscribe(&mut agent).await?;
    let mut window = subscribed(&server).await?;
    let mut third = subscribed(&server).await?;
    let fade = fade(&mut agent).await?;

    done(&mut agent, "timeline_edit", fade).await?;
    window.notified(1).await?;
    third.notified(1).await?;
    assert_eq!(updates(&mut window).await?, 1);
    assert_eq!(updates(&mut third).await?, 1);
    assert_eq!(updates(&mut agent).await?, 0);

    done(&mut window, "timeline_undo", json!({})).await?;
    agent.notified(1).await?;
    third.notified(2).await?;
    assert_eq!(updates(&mut agent).await?, 1);
    assert_eq!(updates(&mut third).await?, 2);
    assert_eq!(updates(&mut window).await?, 1);

    for session in [agent, window, third] {
        session.end().await?;
    }
    Ok(())
}

/// Une écriture au palier de l'historique laisse le rang tel qu'il était
/// (Écarts de SV-269) : la fenêtre doit pourtant l'apprendre, et c'est la
/// révision du service, non le rang, qui le lui dit.
///
/// L'historique des épreuves remonte cent pas (`testing.rs`) : cent
/// fondus de durées alternées l'y mènent, et le cent-unième, de même
/// nature, ne change plus aucun des quatre champs du rang.
///
/// Tue, mutations jouées : la garde qui compare le rang d'historique au
/// lieu de la révision du service.
#[tokio::test(start_paused = true)]
async fn a_write_at_the_depth_of_the_history_is_told_though_its_rank_stays() -> TestResult {
    let workspace = Workspace::new()?;
    let (server, mut agent) = on_a_cut(&workspace).await?;
    let fade = fade(&mut agent).await?;
    let mut ranks = Vec::new();
    for turn in 0..=100 {
        let mut step = fade.clone();
        step["duration"] = json!(if turn % 2 == 0 { "1/2" } else { "1/4" });
        if turn == 100 {
            let mut window = subscribed(&server).await?;
            let rank = done(&mut agent, "timeline_edit", step).await?["history_position"].clone();
            window.notified(1).await?;
            assert_eq!(updates(&mut window).await?, 1);
            window.end().await?;
            ranks.push(rank);
        } else {
            ranks.push(done(&mut agent, "timeline_edit", step).await?["history_position"].clone());
        }
    }
    assert_eq!(ranks[99..], [json!(100), json!(100)]);
    agent.end().await?;
    Ok(())
}

/// Ce que le service sert ne change pas que par le montage : une
/// fermeture du projet par l'agent est dite à la fenêtre, qui relirait
/// sinon un projet qui n'est plus ouvert.
///
/// Tue, mutations jouées : la garde qui compare la révision du montage au
/// lieu de celle du service ; celle qui compare le rang d'historique.
#[tokio::test(start_paused = true)]
async fn closing_the_project_is_told_to_the_other_subscriber() -> TestResult {
    let workspace = Workspace::new()?;
    let (server, mut agent) = on_a_cut(&workspace).await?;
    let mut window = subscribed(&server).await?;

    done(&mut agent, "project_close", json!({})).await?;
    window.notified(1).await?;
    assert_eq!(updates(&mut window).await?, 1);

    agent.end().await?;
    window.end().await?;
    Ok(())
}
