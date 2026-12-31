//! Ce qui ne dit rien : un appel qui n'a rien changé de ce que le service
//! sert, qu'il ait été refusé, qu'il ait abouti sans rien écrire, ou qu'il
//! n'ait fait que lire ou sauvegarder.
//!
//! Chaque épreuve fait suivre ce qui doit se taire d'un fondu posé, qui
//! doit parler, et compte (en-tête de `tests.rs`).

use super::*;

/// Le deuxième critère de SV-276 : une écriture refusée n'émet rien.
///
/// Tue, mutations jouées : la garde qui réveille à chaque prise du
/// projet ; celle qui réveille à chaque prise en écriture.
#[tokio::test(start_paused = true)]
async fn a_refused_write_tells_nothing() -> TestResult {
    let workspace = Workspace::new()?;
    let (server, mut agent) = on_a_cut(&workspace).await?;
    let mut window = subscribed(&server).await?;
    let fade = fade(&mut agent).await?;
    let mut unknown = fade.clone();
    unknown["track_id"] = json!("9999");

    let refused = agent.call("timeline_edit", unknown).await?;
    assert_eq!(refused["isError"], json!(true), "{refused}");
    done(&mut agent, "timeline_edit", fade).await?;
    window.notified(1).await?;
    assert_eq!(updates(&mut window).await?, 1);

    agent.end().await?;
    window.end().await?;
    Ok(())
}

/// Le troisième critère de SV-276 : retirer le fondu d'une coupe nue
/// aboutit sans rien écrire. Le rang ne bouge pas, et rien n'est émis :
/// c'est le cas qui piège une notification posée sur le succès de l'appel.
///
/// Tue, mutations jouées : la garde qui réveille à chaque prise du
/// projet ; celle qui réveille à chaque prise en écriture.
#[tokio::test(start_paused = true)]
async fn removing_the_fade_of_a_bare_cut_tells_nothing_and_keeps_the_rank() -> TestResult {
    let workspace = Workspace::new()?;
    let (server, mut agent) = on_a_cut(&workspace).await?;
    let mut window = subscribed(&server).await?;
    let fade = fade(&mut agent).await?;
    let mut removal = fade.clone();
    removal["op"] = json!("remove_transition");
    if let Some(fields) = removal.as_object_mut() {
        fields.remove("kind");
        fields.remove("duration");
    }

    let removed = done(&mut agent, "timeline_edit", removal).await?;
    assert_eq!(removed["history_position"], json!(0), "{removed}");
    let posed = done(&mut agent, "timeline_edit", fade).await?;
    assert_eq!(posed["history_position"], json!(1), "{posed}");
    window.notified(1).await?;
    assert_eq!(updates(&mut window).await?, 1);

    agent.end().await?;
    window.end().await?;
    Ok(())
}

/// Lire, de toutes les façons que le serveur sert, et sauvegarder ne
/// changent rien de ce qu'une autre session lirait : rien n'est émis.
///
/// Tue, mutations jouées : la garde qui réveille à chaque prise du
/// projet ; celle qui réveille à chaque prise en écriture.
#[tokio::test(start_paused = true)]
async fn reading_and_saving_tell_nothing() -> TestResult {
    let workspace = Workspace::new()?;
    let (server, mut agent) = on_a_cut(&workspace).await?;
    let mut window = subscribed(&server).await?;
    let fade = fade(&mut agent).await?;

    done(&mut agent, "media_list", json!({})).await?;
    agent.resource(URI).await?;
    done(&mut agent, "project_save", json!({})).await?;
    done(&mut agent, "timeline_edit", fade).await?;
    window.notified(1).await?;
    assert_eq!(updates(&mut window).await?, 1);

    agent.end().await?;
    window.end().await?;
    Ok(())
}
