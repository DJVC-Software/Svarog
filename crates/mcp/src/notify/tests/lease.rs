//! Le bail : un abonné dont la session n'a rien demandé depuis trois
//! minutes est retiré à l'écriture suivante, et toute requête de sa
//! session qu'une capacité annoncée permet le fait repartir.
//!
//! L'horloge de tokio, arrêtée (`tests.rs`), est avancée d'un coup : les
//! épreuves n'attendent pas trois minutes. Les durées sont écrites ici en
//! secondes, jamais lues dans le code.

use std::time::Duration;

use super::*;

/// Avance l'horloge arrêtée de `seconds`.
async fn later(seconds: u64) {
    tokio::time::advance(Duration::from_secs(seconds)).await;
}

/// Un abonné muet depuis 190 s n'apprend pas l'écriture suivante, qui le
/// retire ; un autre, qui a lu la ressource 70 s plus tôt, l'apprend.
/// Réabonné, le premier apprend de nouveau.
///
/// Tue, mutations jouées : le bail jamais jugé ; un bail de 300 s ; un
/// bail de 60 s ; la lecture de la ressource qui ne le renouvelle pas.
#[tokio::test(start_paused = true)]
async fn a_subscriber_silent_past_its_lease_is_dropped_at_the_next_write() -> TestResult {
    let workspace = Workspace::new()?;
    let (server, mut agent) = on_a_cut(&workspace).await?;
    let fade = fade(&mut agent).await?;
    let mut silent = subscribed(&server).await?;
    let mut reader = subscribed(&server).await?;

    later(120).await;
    reader.resource(URI).await?;
    later(70).await;
    done(&mut agent, "timeline_edit", fade).await?;
    reader.notified(1).await?;
    assert_eq!(updates(&mut reader).await?, 1);
    assert_eq!(server.subscribed(), 1);
    subscribe(&mut silent).await?;
    done(&mut agent, "timeline_undo", json!({})).await?;
    silent.notified(1).await?;
    assert_eq!(updates(&mut silent).await?, 1);

    for session in [agent, silent, reader] {
        session.end().await?;
    }
    Ok(())
}

/// Chaque requête qu'une capacité annoncée permet fait repartir le bail de
/// sa session : un appel d'outil, chacune des trois listes, la lecture de
/// la ressource, un abonnement repris, un `ping`. Sept abonnés, chacun
/// renouvelé par l'une d'elles à 120 s, apprennent l'écriture de 190 s.
///
/// Tue, mutations jouées : le bail que ne renouvelle pas un appel d'outil ;
/// pas la liste des outils ; pas celle des ressources ; pas un abonnement
/// repris. Et le `ping` servi par `rmcp` sans renouveler, comme avant que
/// le serveur ne le serve ; de même la liste des gabarits.
#[tokio::test(start_paused = true)]
async fn every_request_of_a_session_renews_its_lease() -> TestResult {
    let workspace = Workspace::new()?;
    let (server, mut agent) = on_a_cut(&workspace).await?;
    let fade = fade(&mut agent).await?;
    let mut sessions = Vec::new();
    for _ in 0..7 {
        sessions.push(subscribed(&server).await?);
    }

    later(120).await;
    renew_each(&mut sessions).await?;
    later(70).await;
    done(&mut agent, "timeline_edit", fade).await?;
    for session in &mut sessions {
        session.notified(1).await?;
        assert_eq!(updates(session).await?, 1);
    }

    agent.end().await?;
    for session in sessions {
        session.end().await?;
    }
    Ok(())
}

/// Une requête différente par session, dans l'ordre des abonnés.
async fn renew_each(sessions: &mut [Session]) -> TestResult {
    let [called, tools, listed, templates, read, again, pinged] = sessions else {
        return Err("sept sessions attendues".into());
    };
    done(called, "timeline_inspect", json!({})).await?;
    tools.tools().await?;
    answered(listed, "resources/list").await?;
    answered(templates, "resources/templates/list").await?;
    read.resource(URI).await?;
    subscribe(again).await?;
    answered(pinged, "ping").await?;
    Ok(())
}

/// La requête `method`, sans paramètre, qui doit avoir un résultat.
async fn answered(session: &mut Session, method: &str) -> TestResult {
    let reply = session.ask(method, json!({})).await?;
    if reply.get("result").is_none() {
        return Err(format!("{method} refusé : {reply}").into());
    }
    Ok(())
}
